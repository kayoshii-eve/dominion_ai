# エンジンの設計（M1）

M1 で作るエンジンの型と骨格の設計を記録する。型、関数の形、モジュールの割り当ては `engine/` にある。決定の要点は [ADR 0010](../adr/0010-engine-architecture.md) にある。

ルールブックは `sources/rulebooks/text/` の文字起こしを、その場で読んだ。ページは PDF のページ順（文字起こしの改ページで数えた番号）で書く。ルールは私たちの言葉で書き、文面は写さない。

この文書が書くエンジンの振る舞いは、断りがない限り設計の意図であり、まだ動かしていない。動かしたものは次の順に入った。PR 13 は型の確認だけで入った（`cargo check`、`engine/check_mutations.sh` の変異 28 件、単体テスト 6 件）。区画と乱数（`zones.rs`、`chance.rs`、`ids.rs`）は PR 15 で中身を書いて動かし、「区画と乱数で確かめたこと」の節に書いた。準備、実行のループ、決定、手順の実行、ターンは、実行のループの単位（ブランチ `m1/kernel-loop`、PR 16）で書き、基本カード7種と王国カード5種で対局を最後まで動かした。確かめたことと決めたことは「実行のループとターンで確かめたこと」と「実行のループの単位で決めたこと」の節にある。観測とログ（`observe.rs`、`log.rs`）は観測の単位（ブランチ `m1/observe`、PR 18）で書き、「観測、サンプリング、ログ（観測の単位）」の節に書いた。基本セットの単位（ブランチ `m1/base-set`、PR 17）で、基本セットの王国カード 26 種を全部動かした（「基本セットの単位で確かめたこと」と「基本セットの単位で決めたこと」の節）。2つの単位を合わせた木で両方の検査を動かした結果は「観測の単位と基本セットの単位を合わせた木で確かめたこと」の節にある。`turn.rs` に残る `todo!()` には、準備がほかのカードを名指しして拒むので、どの対局も届かない。`card.rs` の `todo!()` はなくなった。まとめて進める環境（`batch.rs`）は、まだ `todo!()` である。動かした結果として書くものには、コマンドを添える。

## 問題

エンジンは決定点ごとに止まり、止まった位置をデータとして状態に持つ（ADR 0004）。探索のために状態を何百万回も複製し、プレイヤーごとに見えるものだけを返し、人間の対局ログを再生する。これから多くの作業者が、数百枚のカードを別々に書く。形を決めにくくしている制約は次のとおり。

- 試作の複製は 299.2 ns で、69.3% がアロケータだった（`docs/research/language-prototype-measurements.md`）。区画ごとにヒープを持っていた。
- 試作では、止まった位置が、その決定で出した手を全部処理するかをコンパイラが確かめなかった。漏れは実行時の panic で、乱数のエージェントは Possession まで届かなかった。
- 探索は、本物の対局の未来（山札の順番、乱数の状態）を読んではいけない。
- 人間のログは山札の順番ではなく、引いたカードの順番を記録する。しかも相手が普通に引いたカードは出ない（[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0003）。
- 複数枚を選ぶ決定の粒度は、AI の行動空間を決める（`docs/brief.md`）。

## 使い方（呼び出し側から見た形）

型より先に書き、型をこれに合わせた。同じコードが `engine/examples/caller.rs` にあり（G4）、観測の単位から CI が最後まで動かす。まとめて進める環境の部分は、数値の符号化を持つ単位が例に戻す。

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
let replayed = replay(&GameLog { kingdom, rules, fallback_seed, events })?;

// 学習: 1回の呼び出しで全部の対局を1手ずつ進め、呼び出し側の配列に書く。
env.step(&actions, &mut out)?;
```

カードを書く人から見た形。カードは `engine/src/cards/<拡張>/<名前>.rs` の1ファイルで、`data/cards` の同じ名前の項目に対応する。

```rust
// Throne Room: 手札の Action を1枚選んでよい。選んだら2回使う。
fn play(h: Hook<'_, ThroneRoom>, me: Me) {
    h.plan().ask(Choose { me });
}
impl PlaysCards for ThroneRoom {}          // 札を使う手順を書くための宣言
impl Decide<ThroneRoom> for Choose {
    type Answer = Option<Slot>;            // 「してよい」なので Stop がある
    fn resume(self, h: Hook<'_, ThroneRoom>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2);
    }
    /* subject, among, allows */
}

// Vassal: 山札の一番上を表向きに捨て、その札を続きで受け取る（B10）。
fn play(h: Hook<'_, Vassal>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.discard_from_deck(me.owner(), 0).after(Flipped { owner: me.owner() });
}
impl After<Vassal> for Flipped {
    fn resume(self, h: Hook<'_, Vassal>, did: Outcome) { /* did.card が Action なら、使うかを尋ねる */ }
}
```

## 形

データの形が先にある（foundational-thinking に従う）。

**状態は1つの `Copy` の値である。** `State`（`engine/src/state.rs`）は、全部の区画を固定長の配列か固定容量の列で持つ。複製は `let b = a;` のメモリコピーで、`Vec` や `Box` の欄を足すと derive が通らない（E0204）。大きさは 5,734 バイト、最大のフレームは 14 バイト（下の「サイズの測り方」）。

**区画は種類ごとの枚数で持つ。** 手札、捨て札、Supply、廃棄置き場、脇の群は `Counts`（種類ごとの枚数、63 バイト）である。山札は、1枚ごとの位置の列（下が先頭、上が末尾）で、各位置は「分かった種類と、誰が見たか」か「不明」を持つ。不明の位置の札は、誰かが引くか見る時に、`pool`（不明な位置の種類ごとの数）から `Chance` が決める。分かった札は山札のどこにでも置ける。捨て札の一番上は公開なので（Dominion2nd の PDF 9 ページ目）、`Own::discard_top` に1枚分を持つ。場のカードは1枚ずつの記録で持つ。

**乱数は状態の外から渡す。** `State::step(choice, &mut dyn Chance)`。エンジンはシャッフルしない。山札の不明な位置から1枚取る時に、`Chance` がどれかを決める。順番を誰も見ていない間は、1枚ずつ残りから一様に選ぶのと、先にシャッフルするのとは同じ分布になる。

**止まった位置は、型で答えの決まった構造体である。** カードの止まった位置は `Decide`（決定を待つ）、`Selects`（集合を選ぶのを待つ）、`Then`（先の手順の後に続く）、`After`（直前の手順の結果を受け取る）、`Later`（後のタイミングで動く保留効果）のどれかを、そのカードについて実装する（`impl Decide<ThroneRoom> for Choose`）。`Decide::Answer` が答えの型を決め、合法手の一覧と、呼び出し側の手の解読は、同じ `among`、`Answer::parse`、`allows` を通る。

**フックと手順はカードの印を持つ。** `Hook<'_, C>` と `Plan<'_, C>` は、どのカードのものかを型に持つ。あるカードのフックを別のカードのフックに渡すと型が合わず（E0308）、別のカードやエンジンの止まった位置を積むと trait の境界が満たされない（E0277）。札を使う手順（`play`、`replay`、`play_supply`、`play_aside`、`become_card`）は、カードが `PlaysCards` を宣言した時だけ `Plan` にある（E0599）。登録表はその宣言を読む（`Impl::plays_cards`）。`after` は手順が返す `Did` の関数なので、手順の直後にしか書けない。

**効果は手順の列を書き、エンジンが書いた順に実行する（G1）。** フックは `Hook`（フック開始時の状態を読むだけ）を受け取り、`Hook::plan` で `Plan` に変えて手順を足す。`plan` は `Hook` を消費するので、手順を書いた後に状態を読むコードはコンパイルが通らない（E0382）。設計の意図では、フックが返ると、エンジンは手順を逆順にスタックに積み、書いた順に1つずつ、開く窓も含めて最後まで実行する。積む順はテスト `plan_runs_in_written_order` が、取り出して実行するループは自己検査と下のルールのテストが確かめる（「実行のループとターンで確かめたこと」）。

1つの手順の流れは3ファイルで追える。`frame.rs`（実行のループ）から `cards/<カード>.rs`（フックと手順）、そして `turn.rs`（手順の実装）である。

型が守る不変条件。`engine/check_mutations.sh` は、それぞれを破る書き方の代表を1つずつ入れた写しがコンパイルできないことを確かめる。書き方を網羅したのではない。守るのは書き間違いで、わざと破る書き手への証明ではない（下の「検査の限界」）。

- 状態にヒープがない: `#[derive(Copy)]`（E0204）。
- 止まった位置が、自分の出した手を全部処理する: 答えの型が止まった位置ごとに決まる。モードの列挙を増やすと `match` が網羅でなくなる（E0004）。
- 登録漏れがない: 登録表、カードの定数、種別から要るフックの確認は、`build.rs` が `data/cards` と `src/cards/` から作る。手で保つ一覧はない。
- カードのコードが区画を直接変えない: `State` の欄は `cards/` から見えない（E0616）。
- 選択の集合を2回使わず、偽造もしない: `Selection` は複製できず、作れるのは `card.rs` の `pick_answer` だけである（E0382、E0599、E0451）。`pick_answer` を呼ぶには `Steps` が要り、`Steps` を作れるのはエンジンだけである。
- カードのコードは `Me`、`Slot`、`Player`、`CardId` を作れず、エンジンの決定を尋ねられない（E0599、E0423、E0277）。`PlayRef` を作る変異は入れていない（欄が隠れていることは `Me` と同じ仕組み）。
- あるカードが別のカードのフックを動かせない（E0308、E0624）。札を使う手順は宣言が要る（E0599）。反応は攻撃側の札を場に留められない（E0308）。`after` は手順の後にしか書けない（E0599）。`unsafe` は書けない（`forbid(unsafe_code)`）。

公開する面は小さい。`Kingdom::start`、`State::{status, decision, legal, step, observe}`、`Observation::{determinize, legal, decision, size, known, deck_position, unknown}`、`Chance`、`replay`、`VecEnv`。フレームのスタック、区画の配置、誰が何を見たか、ターンの構造、窓、乱数を使う時点は、どれも外から見えない（`pub(crate)` 以下）。

行動空間は `Choice::Card(CardId) | Mode(u8) | Stop` で、`Choice::index` は 0 から 791 である。モードが 0 から 7、Stop が 8、カード番号 `c` が `9 + c` になる（A1）。モードと Stop を先に置いたので、`ids.txt` にカードを足しても、どの番号も動かない。カードの数は 783 で、合計は 792 である。テストは最後のカード（番号 782）が 791 になることも確かめるので、番号の付け替えはそこでも落ちる。カード番号は `data/cards/ids.txt` の行で決まり、追記しかできない（F3）。決定の種類 `DecisionKind` は、尋ねたカードの番号と、そのカードの `frames!` の中の位置で、どちらも手で番号を振らない。

## 統合の決定

土台は案 B である。統括の読みと、案を伏せた審査役の点（B 24、A 21）が一致した。理由は次のとおり。

- 状態は `Copy` でヒープがなく、未来（生成器、山札の順番）を持たない。大きさは案 B の 2,860 バイトに対し、案 A は 6,352 バイトだった。どちらも審査役が各案の骨格で測った値である（`.orchestrate/dominion-engine/reports/m1-arch-judge.md`。案 B は `cargo test -- --nocapture sizes`、案 A は `cargo run --example sizes`、各 1 回）。`.orchestrate/` は git が無視する統括の作業場所で、リポジトリの読者は開けない。使った値は下の「サイズの測り方」の表に写した。
- 情報の型は、プレイヤーごとの種類の数と「見た」印で、サンプリングは見る側の知識を守る。
- 行動空間は全カード共通のカード番号で、番号の意味が王国によって変わらない。
- 止まった位置ごとに型があり、答えの型が止まった位置で決まる。フックは種別に照らして確かめる。

案 A から移したもの（G）と、土台の直し（F）。「実装した」は型と関数の形を置いたという意味で、振る舞いは動かしていない。

- G1 効果の順番: 実装した。フックは状態を読むだけで、`Plan` に手順を足す。引く、捨てる、公開する、見る、獲得する、廃棄する、使う、脇に置く、尋ねる、と +アクション などの数の増減も手順である。数も手順にしたのは、後の拡張で数の増減に割り込むもの（-1 コインのトークン、Possession で所有者に回る勝利点トークン）があるからと、全部を手順にすると「書いた順が実行の順」に例外がなくなるからである。引く手順は途中のシャッフルで止まれる（`When::Shuffle` の窓）。持続の効果の登録だけは手順にしない。誰も割り込めず、フックが返るまで誰にも見えないからである。`#![deny(unused_must_use)]` を付けた。
- G2 場に残る理由: 実装した。場の記録ごとの `keeps`（その札が残る限り残る札の集合）と、保留効果ごとの `hosts`。Throne Room、Royal Carriage、Band of Misfits は `Plan::play` などに自分を渡して、明示的に登録する。スタックからは導かない。Vassal は自分を渡さないので残らない。
- G3 複数枚の選択: 実装した。呼び出し側には、1種類か Stop を1つずつ、非減少の順で出す。ループはエンジンが持ち、カードは `Selects` で集合を頼み、`Selection` を1回だけ受け取る。集合が届かなければならない枚数（実効の最小）は、`min` と `max` と、源にあって `allows` が認める札の数の、一番小さいものである。`max` に達していない間、ある種類を出すのは、その種類以上でまだ選んでいない認められた札（その種類を含む）で、`min` と認められた札の数の小さい方（`pick_legal` の `need`）に届く時だけである。Stop は、集合が `need` に達してから出す。`min` が `max` 以下なら `need` が実効の最小で、どの選び方でも集合は実効の最小より小さくは閉じず、大きさが実効の最小から `max` までの認められた札の集合には、どれもちょうど1つの選び方で届く（`frame.rs` の `pick_legal`。テスト `the_legal_lists_reach_each_set_of_allowed_size_once` が、ランダムな源、最小、最大、`allows` でこれを確かめる）。PR 17 の最初の版は、最も高い種類を先に選ぶと最小より少ない枚数で閉じた（PR 17 のレビュー B。Militia と Poacher で再現した）。自己検査は、閉じた集合が実効の最小より小さければ失敗にする（`Steps::closed_set` が数え、`check_end` が報告する）。`min` が `max` を超える仕様をもつカードはない。そのときも `need` は `min` を読むので、Stop は出さず、集合は `max` で、`min` に届かずに閉じる。届くのは、どの選びも `need` 枚を手の届く所に残す、`max` 枚の集合だけである（Copper、Estate、Smithy 2 枚の手札、`min` 3、`max` 2 では、Smithy 2 枚の集合に届かない）。自己検査は、この閉じ方を最小に届かないものとして数える（動かすカードがないので失敗にならない）。`min` が 1 以上で源に認められた札がない時、合法手は空ではなく `[Stop]` になる。決定が呼び出し側に戻りうる（`auto_single` を無効にした時と、最初の決定を手が1つでも返す規則の時）。基本セットのカードはここに届かない（Militia は手札が3枚を超える時だけ、Poacher の `min` は手札の枚数で抑えられる）。テスト `no_admitted_card_leaves_only_stop` がこれを固定している。
- G4 呼び出し側の例: 実装した。`engine/examples/caller.rs`。
- G5 引きの抜けたログの再生: 観測の単位で実装した。札のない `Drew` と `Top` を `fallback_seed` の乱数で答える（「観測、サンプリング、ログ（観測の単位）」）。これだけではサイトのログを再生できない（後の作業の「再生」）。
- G6 場所による種別: 実装した。`State::types_of(slot, Whose)`。
- G7 1つしか手のない決定: 実装した。`Rules::auto_single`（既定で有効）。`Rules` は状態とログに入る。有効でも、決定を1つも返さなかったターンの次のターンでは、最初の決定を手が1つでも返す。1ターンに多くて1回で、`step` は2ターン以内に戻る（`docs/rules/turn-structure.md` の A1）。
- F1 Band of Misfits と Overlord: 実装した。`Me` に `host`（場に残る札）と `this`（「この札」が指すもの）を分けた。Band of Misfits は `Plan::play_supply`（Dominion-Rules-DarkAges の PDF 5 ページ目）。Overlord は手元の Empires のルールブックの文面で `Plan::become_card` と `acts_as`。どちらが現行かは Q-0007。
- F2 Reckless: 実装した。`EngineFrame::Playing { me, follow }` で、1回の使用の中で指示を2回たどる。値は Trait のカード `Reckless` の `TraitRule` が持つ。
- F3 カード番号の固定: 実装した。`data/cards/ids.txt`、`tools/cards/validate.py`。この直しの回で、`origin/main` の写しとの比較を CI に足した（下の「レビューへの対応」）。
- F4 容量: 型と扱いを決めた。下の容量の表で、準備で拒否する上限のうち `stack_bound`、`pending_bound`、`pinned_bound` の3つは、実行のループの単位が、準備の受け入れる種類について導いて測った（容量の表）。
- F5 観測の型: 実装した。`Observation` は `State` と別の型で、`step` に渡せない。
- F6 フレームに隠れたカードを持たない: この前提はやめた。Library の `Skip` のように、フレームは相手の見ていない札を持ってよい。その代わり、札を名指す欄ごとに誰が知ってよいかを型で宣言し、宣言しないとコンパイルできない（`frame::Holds`、下の「フレームが持つ札と二つの世界の検査（統合の単位）」）。観測とサンプリングはどの決定点でも定義し、観測は宣言どおりに隠す。往復の確認（`observe(determinize(observe(s, p)), p) == observe(s, p)`）は、どの決定点でも両方の見る側について行う。
- F7 Possession の獲得: 形だけ。`Step::Gain` の中で、Possession された人の獲得を所有者の捨て札に行き先ごと変える（Dominion-Alchemy-Rules の PDF 5 ページ目）。

捨てたもの。案 A の `Hosting` フレームからホストを導く方法、王国の中の番号の行動空間、山札をシャッフルして順番を持つ方法、`Scripted` のための2本目のシャッフル。案 B の `Window::used` の3枠は集合にし、Throne Room の `Again` はエンジンの `Step::Play { times }` にまとめた。

## レビューへの対応

PR 13 の第1回の2つのレビュー（`.orchestrate/dominion-engine/reports/review-pr13-a.md` と `review-pr13-b.md`）への直しである。第2回は次の節にある。

- A1 行動空間の番号: モードと Stop を先に、カードを後にした。`from_index` を書き、全番号の往復をテストした（`choice_index_is_stable_and_round_trips`）。Python の型の写しは、このブランチにはない（`grep` で確かめた）。
- A2 `Selection` の偽造: 作る関数を `card.rs` の外から呼べなくし、偽造の書き間違いを `check_mutations.sh` に足した。
- A3 動かしていない振る舞いの書き方: この文書と ADR 0010 で、意図と結果を分けた。2,860 と 6,352 の出典を書いた。
- B1 移動の動詞: 下の「移動の動詞と見た印」。
- B2 トリガーの名前: 窓の答えと `Fired` は `Source`（区画の札、ランドスケープ、State、保留効果）で名前を持つ。酒場マットの札は、エンジンの `Step::Call` が場に出してから `fire` を呼び、呼んだ札自身の `Me` を `Fired::me` に入れる。獲得、廃棄、捨てる時の窓は、動いた札を `Fired::moved` に入れる。
- B3 Clean-up の後の捨て札の一番上: 第1回では手札を先に、場の札を後に捨てる取り決めにした。何も場から捨てないターンに手札の最も大きい種類が見える穴があり、第2回で、捨てた札から `Chance` で選ぶ取り決めに替えた（次の節）。Q-0004 に結びつけた仮定である。
- B4 容量の panic: 下の容量の表。
- B5 足りない手順と読み取り: 下の「M1 が動かす仕組みの通し」と、`Plan` と `State` の該当する関数。
- B6 カードの API の封印: 下の「カードの API の封印」。
- B7 `PLAYS_CARDS`: 第1回では `build.rs` が呼び出しの文字列から導いたが、第2回で型の宣言に替えた（次の節）。
- B8 断る答え: Stop だけにした。「してよい」の選択は `Option<Slot>` か `Option<モード>` で答える。`build.rs` は断る意味のよくある名前（Stop、No、Pass など）のモードを拒むが、これは名前の lint で、意味は読めない。
- B9 付属の種類: `Behavior::COMPANIONS`（Heirloom と、獲得する非 Supply の山）を、準備が読む唯一の場所にした。
- B10 「そうしたら」と一括の手順: `after` の続きが直前の手順の `Outcome`（動いた枚数と最後の札）を受け取る。結果は手順からその続きへ直接渡り、間の窓で別の手順が走っても書き換わらない。枚数が状態で決まる移動は、一括の手順（`discard_selected`、`trash_selected`、`discard_aside`、`deck_to_discard`）か、自分を積み直す続き（Library）で書く。

受け入れた提案。`Plan` に `#[must_use]` を付けた。`Autoplay` を prelude に入れた。検査の限界を下に書いた。`ids.txt` を `origin/main` の写しと比べる確認を CI に足した（`ci/checks/30-engine.sh` と `validate.py --base`）。番号の誤りは最初の1件で報告を止め、大文字小文字の違いと `build.rs` の拒否は直し方を言う。容量の表に、抜けていた行を足した。日本語を直し、用語を `GLOSSARY.md` に足した。`militia.rs` の説明を書き直した。

## 第2回のレビューへの対応

第2回のレビュー（`review-pr13-a-r2.md` と `review-pr13-b-r2.md`）への直しである。この回で、型を変える決定を全部決め、M1 のカードを全部ファイルにした。

欠陥の直し（A の必須 1 から 7）。

- 封印: `Slot`、`Boon`、`Hex`、山札の位置 `Cell` の `Default` を外した。`Player` と `CardId` の欄を `kernel` の中だけにした。`#![forbid(unsafe_code)]` を付けた。`Steps` を作る関数を `kernel` の中だけにしたので、カードのコードは `pick_answer` を呼べない（`Steps` が要る）。`Among`、`KindTable`、`DrawEvent`、`DrawPick`、脇の記録 `Aside` の欄も隠した。どれも `Slot` を手に入れる道だった。
- 山札の位置の符号: 種類の上限 `MAX_KINDS` を 64 から 63 にした。不明の印 `0xFF` は「種類 63 を両方が見た」の符号なので、63 番の種類がなければ、どの分かった位置もこの値にならない。全部の種類と全部の「見た」の値を回すテスト `deck_cell_never_reads_as_unknown` を足した。
- `Played::keeps`: 8 個の配列をやめ、場の記録の集合 `HostSet`（64 ビット）にした。場の記録は 64 なので、何枚の Royal Carriage が同じ札を残しても溢れない。`HostSet` はバイトの配列で持ち、`Played` と `PendingEffect` に揃えの詰め物を足さない。
- Sentry: 見た札がその位置にある時だけ、運命を選べる（`FateOf::allows`）。山札と捨て札を合わせて1枚しかなければ、2つ目の決定は合法な手がなく終わる（Dominion2nd の PDF 8 ページ目、14 ページ目）。順番は `swap_top` をやめ、`place_known` で下の札を上に上げる。
- 数と主張: 変異と単体テストを別に数えた（変異 28、単体テスト 6）。6 語の重なりの主張を直し、自分の走査の結果に替えた（PR の本文）。A が挙げた、ラベルのない文と誤った文（この文書の容量の節と型の不変条件、ADR の封印の文）を直した。
- `docs/rules/open-questions.md`: Q-0004 の仮定をコードに合わせ、Q-0010 に当面の仮定を書いた。
- 重なり: A が挙げた 7 語以上の5行と、自分の走査で 6 語以上だった行を書き直した。

型か書いたルールを変える決定（B の「カーネルの前に必須」）。統括の裁定に従い、B の挙げたページと照らした。

- 窓の時点: Buy フェイズの始めの窓は、Action フェイズが終わった時、最初の財宝の決定の前に開く（`ActionPhase::resume`）。ターンの終わりの窓は、Clean-up で引いた後、このターンの保留効果が消える前に開く（Dominion-Nocturne-Rules の PDF 10 ページ目、11 ページ目）。
- 窓の源: 酒場マットの札は窓で使用済みの印を付けない。マットの枚数が上限になるので、2枚の Ratcatcher を同じ窓で呼べる（Dominion-Adventures-Rules の PDF 5 ページ目）。場に残すだけの保留効果（`hold_until_next_turn`）は窓に出ない。Outpost はこれを使い、次のターンの始めに何もしない。
- 保留効果の名前: `Source::Pending` は保留効果の表の番号で、決定では登録したカードの番号で表す。Boon が登録した保留効果（The River's Gift）も名前を持てる。
- Inheritance: 印の持ち主の Estate は、使う時、窓の候補、Duration の判定で、受け継いだカードのフックを使う（`State::behavior_of`）。
- 見え方: 手札から山札の上は、いつも持ち主だけ。公開してから置く（Bureaucrat）のは別の動詞 `reveal_topdeck` にした。捨て札を探した後の新しい一番上は、どの札が動いたかによらず `Chance` で決める。何枚かを一度に捨てた時と Clean-up の一番上は、捨てた札の中から `Chance` で決める。プレイヤーの選択でも、種類の番号の最も大きい札でもない。仮定として Q-0004 と Q-0009 に書いた。ルールブック（Dominion2nd の PDF 5 ページ目、7 ページ目）は、どの札を上にするかをプレイヤーに任せている。偶然の一番上は、ルールブックが許す並べ方の1つだが、手札の札を場の札の下に隠す選択をプレイヤーから取り上げる。裁定に従い、この違いを報告した。
- 山札: 山札から札を取る動詞は全部、山札が足りない時、残りの位置の種類を先に固定し、シャッフルした札をその下に置く（Dominion2nd の PDF 8 ページ目、`zones.rs` の説明）。
- 追加ターン: プレイヤーと種類ごとの数をやめ、順番を持つ列（プレイヤー、種類、数）にした（`ExtraTurns`）。容量と、満杯の時の扱いは下の容量の表にある。別のターンに予約された Possession のターンの順は Q-0011 でユーザーに聞く。
- 準備の上限: `stack_bound`、`pending_bound`、`pinned_bound` は決めない。B は今の式が M1 の正しい王国を拒むことを示した。カーネルの単位が、実際のフレームから導き、M1 の乱数の対局で深さと表の使用を測り、M1 の正しい王国を1つも拒まないようにする。
- 2つの裁定: Trait が指示を2回たどる時、Way は2回たどらない。Way は指示の代わりなので、2回目の対象がない（DomPlunder の PDF 8 ページ目）。何枚かを一度に廃棄する時は、全部を先に動かし、廃棄で起きることをその後に解決する（Dominion-Rules-DarkAges の PDF 3 ページ目、6 ページ目）。エンジンは、全部を動かした後、札ごとに1つの廃棄の窓を開く。札をまたいで解決の順を選ぶことは後の作業で、M1 の Tomb では結果が変わらない。

ターンの手順は `docs/rules/turn-structure.md` に、窓ごとに番号を振って書いた。

カードの API（B の「カードの前に必須」）。

- 文字列でなく型で守る: `build.rs` が呼び出しの名前で使う札を導くこと、ファイルの `Plan` の呼び出しを数えること、ループの語を拒むことをやめた。代わりにフックと手順にカードの印を付け（`Hook<'_, C>`、`Plan<'_, C>`）、札を使う手順を `PlaysCards` の宣言のある `C` にだけ置いた。登録表は宣言を読む。手順の入れ物 `Steps` は状態の外にあり複製されないので、32 個を超えるとヒープに移り、上限はない。本当の上限はフレームの積みで、`Steps::flush` が実行時に確かめる。断る名前の確認は名前の lint として残した。
- 反応: `Fired::attack` は `AttackId` で、受け取るのは `Plan::unaffected` だけである。攻撃側の `Me` は渡さない。Royal Carriage と Merchant は `Fired::play`（`PlayId`）を読む。`AttackPlayed` の窓では `play` は空である。
- `after`: 手順の関数が返す `Did` にだけある。手順の前にも、`ask` の後にも書けない。
- 保留効果のフレーム: 自分の値を持たない（大きさ 0 をコンパイル時に確かめる）。持ち主は `Fired::player` から取る。保留効果の数の上限は、種類、Boon、ランドスケープ、State の `later` の変種を足し合わせる。
- 足りなかった手順と読み取り: `add_potions`。`Behavior::KEEP_UNTIL_CLEANUP`（Boon を Clean-up まで手元に置く）。`Live::Held`（その State を持つプレイヤーに働くトリガー）、`return_state`、2面の State を1枚として扱う `take_state`。State の得点（`SCORE` を持つ人ごとに1回）。山札の公開（その場に残す）`reveal_in_place` と山札の上から手札へ `top_to_hand`。捨て札の公開 `reveal_discard` と、名前を言って捨て札から山札へ `discard_to_deck_shown`。種別で絞った一括の捨て `discard_aside_of` と、脇の群を山札に混ぜる `shuffle_aside_into_deck`。分かった札を選んだ順に戻す `place_known`。prelude に `ReceiveFn` と `StateCard`。

## カードの API の封印

カードのファイルは crate の中にあるので、`pub(crate)` のものは全部カードから呼べる。そこでエンジンのモジュールを `engine/src/kernel.rs` の下にまとめ、カードに見せないものを `pub(in crate::kernel)` にした。`cards/` は `kernel` の外にある。この封印は書き間違いを防ぐためのもので、わざと破ろうとする書き手に対する保証ではない。カードが同じ crate にある限り、`pub(crate)` のものは呼べる。カードを別の crate に移せば、この種の道は全部なくなる（後の作業）。

- `Me` の欄と作る関数: カードは自分の `Me` を受け取って渡すだけで、作れない（`Me::default()` は E0599）。
- `Slot`、`Player`、`CardId` の中身: カードは決定、トリガー、`State::slot_of` から `Slot` を得る。番号から作れず（E0423）、`Slot::default()` もない（E0599）。`Player` は `P0`、`P1` と受け取った値だけ、`CardId` は `id::名前` だけを使う。
- `PlayRef`、`AttackId`、`PlayId` の欄と作る関数、`State` の欄: 区画と場の記録を直接読めない（E0616）。
- `Plan::engine` とエンジンの印 `Engine`: ターンの構造の決定は `Decide<Engine>` で、カードからは名前を書けない。`Village` の手順に `Buys` を積むと、`Buys: Decide<Village>` が満たされない（E0277）。
- `Selection`: 中身も作る関数も `card.rs` の中だけにある（E0451）。作る `pick_answer` は `Steps` を受け取り、`Steps::new` は `kernel` の中だけにある（E0624）。
- 別のカードのフック: 印が違うので渡せない（E0308）。登録表の `Impl::play` などは `Steps` を受け取るので、カードからは呼べない（E0624）。

カードが読むのは `State` の `pub(crate)` の関数である。`count`、`size`、`any`、`known_top`、`owned`、`empty_supply_piles`、`phase`、`turn_has`、`previous_turn_was_mine`、`played_this_turn`、`slot_of`、`types_of`、`cost_of` など。

## 検査の限界

型と `build.rs` が捕まえないものを書く。どれもカードのテストで捕まえる。

- 封印は書き間違いへの守りで、わざと破る書き手への保証ではない。A が第2回で見つけた道と、今の状態。
  - `pick_answer` は `pub(crate)` で、`State` は `Copy` なので、カードは状態の写しを作れる。A の道は、写しと `Steps::default()` で `pick_answer` を呼び、2つ目の `Selection` を作るものだった。`Steps` の `Default` を外し、作る関数を `kernel` の中だけにしたので、この道は通らない（変異 `card_runs_a_hook_through_the_registry` が同じ壁 E0624 を確かめる）。
  - `unsafe { core::mem::zeroed::<Selection>() }`: `#![forbid(unsafe_code)]` で通らない（変異 `unsafe_in_a_card`）。
  - `Slot::default()`、`Boon::default()`、`Hex::default()`、`Player(9)`: `Default` を外し、欄を隠した（変異 `slot_default`、`player_from_a_number`）。
  - 残る道: カードは同じ crate にあるので、隠していない `pub(crate)` のものは全部呼べる。カードを別の crate に移すまで、封印は網羅の証明ではない。
- `build.rs` の断る名前の確認は名前の lint で、`Skip` や `Keep` のような別の名前は通り、本当の選択肢の `Nothing` は拒まれる。意味は読めない。
- `PlaysCards` を宣言して札を使わないカードは、準備の上限を大きくするだけで、誤りにはならない。宣言のない札を使う手順はコンパイルが通らない。
- crate は、カーネルの単位まで `dead_code` と `unused_variables` を許している（`engine/src/lib.rs`）。そのため `-D warnings` が通っても、`Hook` や `Me` を無視するフックや、誰も呼ばない関数は見つからない。中身を書く単位でこの許可を外す。
- Attack と Duration の種別は、フックを要求しない。`attack_others` を呼ばない Attack や、後の効果を登録しない Duration もコンパイルが通る。
- `plan` の前に読んだ値は、先の手順が走った後には古い。「引いた後の手札の枚数」を `plan` の前に読むと、引く前の枚数になる。コンパイラは止めない。後の値は続き（`then`、`after`）で読む。
- `h.plan();` だけの文はコンパイルが通らないが、`let _p = h.plan();` は通る。
- 1つのフックが書く手順の数に上限はない。`Steps` は 32 個を超えるとヒープに移る。本当の上限はフレームの積み（`STACK_CAP`）で、`Steps::flush` が実行時に確かめ、超えれば容量の表の行を名指しして止まる。準備でこれを届かなくする `stack_bound` は、受け入れる種類について導いて測った（容量の表）。
- 必須の `Slot` の決定に合法な手がない時、そのフレームは何もせずに終わる。その `resume` に書いた手順は走らない。決定の有無にかかわらず走らせる手順は、決定の後にフックの中で書く（Bandit の捨てる手順）。

## 移動の動詞と見た印

`Zones::apply` を書く前に、動詞の全部を `engine/src/zones.rs` の `Move` に決めた（B1）。見え方は動詞が決め、カードは選ばない。見え方は前の移動によっても変わらない。中身を書いた単位で、この一覧が足りないことが分かった。Clean-up の一括の捨てと、Inheritance の長く脇に置く記録への移動を足し、場に入る移動を `Move` から `Zones::enter_play` に移した（場の記録の番号を返すため）。PR 15 のレビューへの直しの回で、`reveal` の印の数え方、一括の移動の山札全体での扱い、Clean-up の手札の印を変えた。下の表はその後の形である。

| 動詞（`Plan` の関数） | 元から先 | 見え方 |
|---|---|---|
| `draw` | 山札の上から手札 | 持ち主 |
| `look_top` | 山札の上（動かさない） | 持ち主 |
| `reveal`、`reveal_hand` | 手札（動かさない） | 公開。`reveal` 1回が付ける印は、その種類に1枚まで |
| `reveal_top` | 山札の上から表向きの脇の群 | 公開 |
| `reveal_in_place` | 山札の上（動かさない） | 公開 |
| `top_to_hand` | 山札の上から手札 | 公開 |
| `reveal_discard` | 捨て札全部（動かさない） | 公開 |
| `gain` | Supply から捨て札、手札、山札の上 | 公開 |
| `trash`、`trash_selected`、`trash_from_deck` | どこからでも廃棄置き場。`trash_selected` は山札全体（`Loc::Deck`）からは何もしない | 公開 |
| `discard`、`discard_from_deck` | 1枚を捨て札へ | 公開 |
| `discard_selected` | 何枚かを一度に捨て札へ。山札全体（`Loc::Deck`）からは何もしない | 枚数が公開。一番上は捨てた札から `Chance` |
| `discard_aside`、`discard_aside_of` | 表向きの脇の群（またはその中の1つの種別）を一度に捨て札へ。種別は手順が `types_of` で種類の集合にして渡す | 公開。一番上は `Chance` |
| `shuffle_aside_into_deck` | 表向きの脇の群と山札を混ぜる | どの位置かは非公開 |
| `deck_to_discard` | 山札全部を捨て札へ | 非公開 |
| `topdeck` | 手札から山札の上 | 持ち主（いつも） |
| `reveal_topdeck` | 手札から山札の上、途中で見せる | 公開 |
| `discard_to_deck` | 捨て札を探して山札の上 | 持ち主 |
| `discard_to_deck_shown` | 名前を言った札を捨て札から山札の上 | 公開 |
| `set_aside` | 手札から表向きの脇の群 | 公開 |
| `place_known` | 山札の上の分かった札を上の位置へ | 持ち主 |
| 使う、呼ぶ、酒場へ | 場への出入り（入るのは `Zones::enter_play`、出るのは `LeavePlay`） | 公開 |
| シャッフル | 山札に残る位置を先に固定し（誰も見ていない分かった位置）、捨て札をその下の不明な位置へ | 非公開 |
| Clean-up | 手札と、場に残らない札を、一度に捨て札へ | 枚数が公開。一番上は捨てた札から `Chance`。場の札は公開、手札の残りは持ち主の移動。手札は全部動くので、相手が手札に付けていた印は捨て札に移る |
| Inheritance | Supply から長く脇に置く記録へ | 公開 |

見た印の決まり。

- 公開の移動では、両方が札を知る。見た印は札と一緒に動く（`hand_seen`、`discard_seen`、両方が見た山札の位置）。
- 見た印は、相手が証明できることの下限である。手札の札を見せる `reveal` は、その種類の印を1枚までしか付けない。同じ種類を2回見せても、相手には同じ札をもう一度見たのと区別できず、2枚目は証明できないからである。同じ種類を何枚か同時に見せる動詞が要る時は、枚数を持たせる（M1 のカードにはない）。
- 一括の移動（`discard_selected`、`trash_selected`）は、山札全体（`Loc::Deck`）からは何もしない。`Loc::Deck` からの移動は一番上の位置しか取れないので、数えた枚数と動く札が合わず、動かなかった種類が一番上に見えてしまう。山札の位置から選ぶ時は `Loc::DeckTop` を使い、M1 のカードに山札全体から選ぶものはない。
- 持ち主の移動では、持ち主が札を知る。Possession のターンは、ターンを操る人も知る。相手には、元からは見えない札が出て行き、先には不明な札が入る。
- 何枚かを一度に捨てる時と Clean-up では、枚数は公開で、捨てた札の中から `Chance` が選んだ1枚が一番上として公開になる。残りは持ち主の移動として扱う。ただし Clean-up は手札を全部動かすので、相手が手札に付けていた印はそのまま捨て札に移る。Dominion2nd の PDF 7 ページ目と 12 ページ目が、一番上以外は見せなくてよいとする。どれを上にするかはルールブックではプレイヤーに任されている（同 5 ページ目、7 ページ目）。決定にすると毎ターン1つ増えるので、統括の裁定で偶然にした。仮定で、Q-0004 と Q-0009 に結びつけた。
- 見た印のある区画から、相手の見ていない札が出て行く時は、印のある全部の種類の数を1つずつ下げる（0 で止まる）。出て行った札が、どの種類でもありえたからである。本当の種類だけを下げると、相手は「どの札が出たか」で違う2つの状態を見分けられてしまう。
- シャッフルは捨て札を山札の不明な位置にし、捨て札の見た印と一番上を消す。
- 捨て札から札が離れた後（探して取る Harbinger、The Moon's Gift、Bad Omens のほか、捨て札から使う、廃棄する時も）、新しい一番上は、どの札が動いたかによらず残りから `Chance` で決めて公開する。動いた札が一番上だった時だけ決め直すと、一番上が変わったかどうかで、相手に山札の上の種類が分かってしまう。捨て札の順番は保たなくてよい（Dominion2nd の PDF 9 ページ目）。Q-0004 に結びつけた仮定である。
- 山札から札を取る動詞は全部、山札が足りない時、残りの位置の種類を先に `Chance` で固定し（誰も見ていない分かった位置になる）、シャッフルした捨て札をその下の不明な位置にしてから動く（Dominion2nd の PDF 8 ページ目）。固定とシャッフルは `Move::Shuffle` が行い、動詞は自分ではシャッフルしない。手順が、足りない時に先に `Shuffle` を行い、シャッフルの窓を開く。不明な位置の札は1つの `pool` から決まるので、先に固定しないと、古い札と新しい札が混ざり、1枚の山札を見る Sentry がシャッフルした札を見てしまう。
- 札が元の場所を離れた後の移動は何もせず、`Outcome::moved` を 0 にする。`Counts` は引く前に確かめるので、下に溢れることはない。
- Possession のターンに、所有された人の札を廃棄する動詞は、札を廃棄置き場でなく `Loc::PossessedTrash` に置く（Dominion-Alchemy-Rules の PDF 5 ページ目）。`Zones::apply` は、`controller` が `owner` と違う時をこのターンとして読む。
- Library の引きは、引いた札を `after` の続きに渡す。山札を空にしてシャッフルしても、表向きの脇の群は混ぜない（Dominion2nd の PDF 13 ページ目）。
- 山札の分かった位置は、山札のどこにあってもよい。Bureaucrat の連続や、後の拡張の途中に置く札もこの列で表せる。

## 受け入れた交換条件

- 状態は 5,734 バイトで、案 B の 2,860 バイトの約 2 倍である。内訳は下の「サイズの測り方」の表にある。代わりに、設計の意図では（動かしていない）山札の位置、場の記録、保留効果、追加ターンの容量に、上限での扱いが決まり、入れ子の使用とその残る理由を表せる。複製の時間は、暫定で 1 回 53.9 ns と測った（「実行のループとターンで確かめたこと」）。
- 同じ種類のカードを区別しない区画を受け入れる。代わりに状態が小さく、山札の順番が引くまで存在せず、ログの再生が1枚ずつの引きでできる。
- 複数枚の選択は決定の数が増える（Militia で2枚捨てるなら2回）。代わりに行動空間が 792 の固定長で、組み合わせごとに道が1本になる。
- 全部の効果が手順なので、フックの中で自分の手順の結果を読めない。読むには続きを登録する。代わりに、設計の意図では書いた順が実行の順になり、後の拡張で割り込みや置き換えの窓を足しても、カードの形が変わらない。
- `State` は生成器を持たないので、呼び出し側が `Chance` を隣に持つ。代わりに、探索が本物の未来を読めず、記録、再生、シードの対局が同じ `step` を通る。
- エンジンのモジュールを `kernel` の下に置いたので、パスが1段深い。`lib.rs` が各モジュールを crate の根に出し直すので、コードは `crate::turn::Step` のまま書ける。
- カードの止まった位置は、どのカードのものかを型に書く（`impl Decide<ThroneRoom> for Choose`、`Hook<'_, ThroneRoom>`）。書く量は増えるが、別のカードのフックや止まった位置を使う書き間違いがコンパイルで止まる。

## 比べた別の形

- カードをデータにして、効果を解釈器で動かす。採らなかった。カードの中身をコンパイラが確かめられず、Possession や Band of Misfits のたびに命令が増える。
- 答えのログから効果を毎回やり直す。カードは読みやすいが、止まるたびにスナップショットが要り、Library のような繰り返しで再実行が二乗になる。
- フックが状態を直接変え、`Flow` を返す形（案 B のまま）。採らなかった。即時の操作と積む操作が混ざり、2行を入れ替えても通って、実行の順が変わった（審査役の確認）。

## 未決の問いと危険

- 区画を種類の数で持つ前提は、全カードで成り立つか。手札や捨て札で同じ種類を1枚ずつ区別するカードが来たら、区画の形を変える（ADR 0010 の見直しの条件）。
- Clean-up の後の捨て札の一番上（Q-0004）、Reaction の再使用（Q-0005）、Overlord の文面（Q-0007）、コストの比べ方（Q-0008）、何枚かを一度に捨てた時のログ（Q-0009）、Possession の所有者に見えるもの（Q-0010）、別のターンに予約された追加ターンの順（Q-0011）。
- `types_of` と `cost_of` に、Inheritance、Trait、コストの減少を全部入れないと、選択の絞り込みと購入がずれる。
- 準備の拒否（容量の表）のうち、`stack_bound`、`pending_bound`、`pinned_bound` は、基本セットの 33 種について導いた。場に残る種類（Duration）、場に残すだけの項目、酒場マットの札、ランドスケープのトリガーを受け入れる時に、その単位が式を広げて測り直す。

## 次に作るもの

区画、実行のループとターン、基本セットの全部の王国カードは動く（下の節）。次は、試金石の仕組み（Duration、Reserve、Possession、Way、Trait、Boon と Hex と State、Event と Debt、追加ターン）を、準備の `RUNS` に足しながら動かす。そのたびに準備の3つの上限の式を広げ、自己検査で測り直す。観測とサンプリング、ログからの再生、まとめて進める環境は、それぞれの単位で書く。

## 区画と乱数で確かめたこと

区画と乱数の単位（ブランチ `m1/kernel-zones`）で、`zones.rs`、`chance.rs`、`ids.rs` の `todo!()` を全部書いた。テストは `cd engine && cargo test --locked` で動き、どれもシードを固定しているので、同じ結果になる。

- 枚数が保たれる: 2人戦、24 種類、305 枚の区画で、1,000 個のシードから 120 回ずつ、合わせて 120,000 回の合法な移動を乱数で選んだ。`Move` の全部の動詞と `enter_play` が、それぞれ 1,000 回以上入る。毎回、`census` が準備の数と等しいこと、見た印が本当の数を超えないこと、山札の不明な位置の数が `pool` の枚数と等しいこと、`len` より後の位置が不明の印であること、捨て札に札がある時だけ一番上があり、それが捨て札にあることを確かめた（テスト `random_legal_moves_conserve_every_card`）。札が元の場所にない移動は、区画も `Chance` も変えない（テスト `moves_whose_card_is_gone_change_nothing`）。回数は `cargo test --locked --lib -- --nocapture random_legal moves_whose` が表示する。
- 動詞の表: 上の表の行ごとに1つのテストがあり、名前は `row_` と行の最初の列である。元と先の枚数、誰が知るか、両方の区画の見た印を確かめる。
- 山札の決まり: 分かった位置を上から順に引く。見た位置は後で同じ札として引かれる。2枚の山札に4枚を求めると、2枚を先に固定し、シャッフルした札をその下に置く（山札から取る 8 つの動詞で）。シャッフルは相手が捨て札について見たことを消す。`len` より後の位置を不明の印に戻すので、同じ局面の2つの状態は等しい。
- 引きの分布: 3 Copper、2 Silver、1 Gold の不明な山札を 60,000 回引き切り、位置ごとの種類の数と、最初の2枚の種類の組の数が、二項分布の期待値から標準偏差の 5 倍以内にあることを確かめた。27 個の数のどれかが正しい実装で外れる確率は、和の上界で 1.6e-5 以下である（テスト `the_lazy_draw_has_the_distribution_of_a_shuffle`）。
- 乱数: 生成器は SplitMix64（Steele、Lea、Flood の OOPSLA 2014 の論文と、Vigna の参照実装 `splitmix64.c`）にした。依存を足さず、どのプラットフォームでも同じ列になる。`rand_xoshiro` の公開のテストにある 50 個の参照値を再現する（テスト `rng_reproduces_the_published_splitmix64_values`）。範囲の乱数は Lemire の掛け算と棄却の方法である。棄却の条件は2つの関数で確かめた。非公開の `below_with` には選んだ入力を直接与える（テスト `below_rejects_exactly_the_surplus_inputs`、n = 3 と 2^63 + 1）。公開の `Rng::below` には、最初の値が選んだ入力になる種を作って通し、積の下半分が 0、しきい値の下、しきい値、その上、n − 1、n になる 22 個の場合で、結果と読んだ値の数を独立の Python の実装と比べる（テスト `below_rejects_exactly_the_inputs_lemire_s_method_rejects`）。`Rng::below` の値そのものも、9 個の n で同じ Python の実装と比べる（テスト `rng_and_below_match_an_independent_reference`）。3 × 2^30 の範囲で 300,000 回引いて偏りがないことを測った。Boon と Hex は、立っているビットから一様に選ぶ。12 個の番号の空でない部分集合の全部で、選んだ番号が集合の中にあることも確かめた。
- 見た印が漏らさないこと（PR 15 のレビューの独立のテストを取り込んだ）: 公開の履歴が同じで、隠れた札だけが違う2つの局面で同じ移動を続け、相手に見えるものが違った所で止める。それまでの間、相手の印は2つの局面で等しい（テスト `marks_never_tell_apart_two_worlds_the_other_player_cannot`。`reveal` を含む）。`reveal` で同じ種類を2回見せた手札が、その種類を1枚持つか2枚持つかで印が変わらないことは、テスト `showing_one_kind_twice_proves_one_copy_whatever_the_hand_holds` が確かめる。比べた回数は `cargo test --locked --lib -- --nocapture marks_never` が表示する。
- 枚数が保たれる、別の選び方: 3 から 6 種類の小さな対局で、合法かどうかを問わずどの動詞もどの引数でも選び、選択と場への出入りを間に混ぜても、`census` と上の不変条件が保たれる（テスト `conservation_holds_under_any_verb_with_any_argument`）。回数は `cargo test --locked --lib -- --nocapture any_verb` が表示する。
- 間に見る、山札の上に置く、シャッフルが入っても、引きはシャッフルと同じ分布になる（テスト `looks_a_topdeck_and_a_reshuffle_between_draws_keep_the_distribution_of_a_shuffle`）。
- 一番上の偶然: Clean-up、何枚かを一度に捨てる時、脇の群を捨てる時の一番上は、捨てた札から `Chance` で選ばれ、各種類が持つ枚数の割合で出る（テスト `the_top_after_a_bulk_discard_is_drawn_by_chance_from_the_cards_discarded`）。
- 確かめていないこと: ログからの再生の `Script` と `Recorder`（`log.rs` はこの単位の範囲の外で、`todo!()` のまま）。状態の複製の時間。ターンの手順からの呼び出し（まだない）。
- PR 15 のレビュー（`.orchestrate/dominion-engine/reports/review-pr15.md`、リポジトリの外）の FOR THE NEXT UNIT の8項目は、ターンと実行のループの単位のために記録した。統括が持ち越し、この単位では実装していない。

## 実行のループとターンで確かめたこと

実行のループの単位（ブランチ `m1/kernel-loop`）で、準備（`setup.rs`）、フレームの積みと実行のループ（`frame.rs`）、決定（`decision.rs`）、状態の読み取り（`state.rs`）、手順の実行とターン（`turn.rs`）を書いた。準備が受け入れるのは、基本カード7種と王国カード5種（Village、Smithy、Festival、Laboratory、Market）だけである（`setup.rs` の `RUNS`）。ほかのカードは、準備が `SetupError::NotRunYet` で名指しして拒む。そのため、`turn.rs` と `card.rs` に残した `todo!()`（Event の購入、Debt の返済、Way の選択、窓の源の解決、Reckless の返却、Royal Carriage、Band of Misfits、Way of the Mouse、Overlord、酒場の札、Boon、Hex、State、Attack の相手ごとのループ）には、どの対局も届かない（テスト `setup_refuses_every_card_the_loop_does_not_run_by_name`）。

- 自己検査: `engine/src/selfcheck.rs` が、王国ごとに対局を最後まで進める。王国は5種の空でない部分集合を一様に選ぶ。毎手、`census` が準備の数と等しいこと、区画の不変条件（`Zones::violation`）、フレームの積みが準備の上限以内であること、保留効果の数、選択が残っていないこと、合法手のない決定がないことを確かめる。1手の間にターンが変わらなければ、手から数えた使用の数を、エンジンのこのターンの使用の数（`Turn::played`）と比べる。終わった対局では、エンジンの得点を札から数え直した値と比べる。エージェントは、一様な乱数（`Uniform`）と、払える中で最も高い札を買う（`Greedy`）の2つである。偶数番の対局は `Rules::auto_single` を有効に、奇数番は無効にする。打ち切りのターン数は自己検査の値で、エンジンの決まりではない。`cd engine && cargo run --release --locked --example selfcheck -- 50000 1000 20261216 1000` を HEAD 821afee で1回実行した結果は次のとおり。同じコマンドを HEAD 8c50210 で実行した時も、下の数は全部同じだった。
  - Uniform: 50,000 局。`step` は 23,644,740 回で、そのうち2つ以上の合法手がある決定は 17,197,173 回。打ち切り 0、panic 0、census の不一致 0、不変条件の破れ 0。
  - Greedy: 50,000 局。`step` は 9,773,718 回、決定は 6,403,491 回。打ち切り 0、panic 0、census の不一致 0、不変条件の破れ 0。
  - カードごとの使用（Uniform、Greedy の順）: Copper 10,083,620、5,490,579。Silver 1,389,809、1,391,370。Gold 52,888、1,090,735。Village 388,715、574,895。Smithy 230,370、561,198。Festival 67,815、154,926。Laboratory 71,011、157,485。Market 67,629、154,230。
- 再生: 同じ実行の最後で、1,000 局のすべてについて、シードと記録した手から再生した最後の状態が元と等しかった。途中の決定点で写した状態を別の手で最後まで進めても、元の状態は変わらなかった（出力の行 `replay games=1000 replays_equal=1000 copies_independent=1000`）。
- 準備の上限（容量の表の3行）。
  - `stack_bound`: `setup.rs` の `stack_bound_of` が、ループの積むフレームから種類ごとに導く。使用の下には、Action の決定と `Resolved` の2つがあり、財宝なら財宝の決定、`PlayAll`、`Resolved` の3つがある。使用は `Played` の窓と `Playing` を積み、Attack なら `AttackPlayed` の窓を足す。`Playing` はフックの書くフレーム（`RUNS` の `plan`）に替わる。実行中の手順は、自分の代わりに2つまで積む（シャッフルの窓ともう一度の引く手順、または移動の窓と `Deliver`）。使用の外で最も深いのは Clean-up の 4 である。`plan` は、テスト `each_hook_writes_the_frames_setup_counts` がフックを実際に動かして数える。上限は、Market のある王国で 7、基本カードだけなら 5 になる（テスト `the_stack_bound_follows_the_deepest_kind`）。自己検査で測った最大は 7 で、上限と等しい。
  - `pending_bound`: 受け入れる種類はどれも保留効果を登録しないので 0。測った最大も 0。
  - `pinned_bound`: 受け入れる種類はどれも別の札を使わず、何も登録しないので、固定される場の記録は解決中の使用の1枚だけで、1。測った最大も 1。
  - どの値も容量（96、24、64）より小さく、受け入れる王国を1つも拒まない。
  - ほかに測った最大は、生きている場の記録 29（Greedy）、山札の長さ 78、1局の札の総数 220（基本の山 150、初期の山札 20、王国の山 50）。`DECK_CAP` の 320 より小さい。測るのは `Steps` で、`flush` のたびに記録する（`Steps::measuring`）。`Steps` は状態の外にあるので、測っても対局は変わらない。
- ルールのテスト（`turn.rs` の `rules` と `setup.rs` のテスト。ルールブックのページをコメントに書いた）: 初期の山札と手札、2人戦の山の大きさ、Province の山が空になったターンの終わりでの終了、Supply の山が3つ空なら終わり2つなら続くこと、得点と同点の決まり、1ターンの Action、Buy、コインの数、Clean-up の捨てと引き、まとめて出すモードが自動で出してよい財宝だけを出すこと。
- 決定のテスト: この単位で届く決定は、Action、財宝、購入の3種類である。窓は候補がないので決定にならない。それぞれで、合法手の一覧、拒まれる手が状態を変えないこと、各合法手が受け入れられることを確かめた（テスト `the_action_decision`、`the_treasure_decision`、`the_buy_decision`）。`auto_single` を無効にすると1つしか手のない決定が返ることも、`the_action_decision` が確かめる。
- 速さ（暫定）: 共有のマシン（Apple M4 Max、16 コア）で、`cd engine && cargo run --release --locked --example speed -- 10000 10000000` を1回実行した。HEAD 821afee で、直前と直後の 1 分の load average は 3.19 と 3.18（`sysctl -n vm.loadavg`）。一様な乱数のエージェントが、5種の王国で 10,000 局、3,609,448 回の決定を 3.779 秒で進めた。1秒あたり 2,646 局、955,103 回の決定である。最初の対局の 200 手目の状態（5,732 バイト）の複製は、1,000 万回で 0.539 秒、1回 53.9 ns だった。どれも1回の測定で、ほかの測定とは比べていない。
- 受け入れるカードが通らない道: 集合を選ぶ決定（`pick_legal`、`apply_pick`）と、`after` への結果の受け渡し（`Deliver`）とカード自身の決定は、準備の確認を通さずに作った対局で、Cellar と Vassal を使って確かめた（テスト `a_set_pick_runs_one_kind_per_decision_in_non_decreasing_order`、`an_after_frame_receives_the_outcome_of_the_step_above_it`）。カードの振る舞いのテストではなく、ループのテストである。追加ターンの列 `ExtraTurns::end_turn` は、列の型と 2,000 通りの 30 ターンの並びで比べ、満杯の時の扱いも確かめた（テスト `end_turn_follows_the_queue_model`、`a_full_queue_joins_a_matching_entry_or_counts_the_turn_dropped`）。
- レビューの後の直し（PR 16 の直しの回）。レビュー役が植えた誤り 45 件のうち 10 件は、どのテストも落とさなかった。次のテストを足した。
  - ルール（`turn.rs` の `rules`）: 使わなかった Action、Buy、コインが次のターンに残らないこと（`unused_actions_buys_and_coins_are_gone_at_the_next_turn`）。コストと等しいコインで買え、1 少ないと買えないこと（`a_card_is_bought_with_coins_equal_to_its_cost_and_not_one_less`）。Province が1枚残るターンでは続き、0 枚で終わること（`one_province_left_goes_on_and_none_left_ends_the_game`）。Copper の山も空の山に数えること（`the_copper_pile_counts_among_the_three_empty_piles`）。Night の決定は Night の種類がある時だけ出ること（`the_night_decision_appears_only_with_a_night_kind`。準備の確認を通さずに Werewolf を入れて作り、使わない）。
  - 決定: `Legal::write_mask` が、届く3種類の決定で、行動の空間の全部の番号について合法手の一覧と答えの道に一致し、空間の外に書かないこと（`the_mask_matches_the_legal_list_and_the_answer_path`）。
  - 自己検査（`selfcheck.rs`）: 確認ごとに、壊した状態を渡すと失敗を報告すること。census の不一致、区画の不変条件、スタックと保留効果の上限、残った選択、合法手のない決定、使用の数の不一致、得点の数え直し、固定される場の記録の上限。区画の不変条件はどの動詞でも壊せないので、`zones.rs` にテスト専用の `break_discard_top` を足した。複製の確認は、写しと元を同じ手で進めて比べ、別の手で最後まで進めた写しの後に元を保存した写しと比べる形に替えた（PR 16 のレビューの copy_same）。`State` は `Copy` なので、前の確認は失敗できなかった。`cd engine && cargo run --quiet --release --locked --example selfcheck -- 0 1000 20261216 1000` の出力は `replay games=1000 replays_equal=1000 copies_independent=1000` だった。
  - 引く回数の上限: 終わらない対局は、実行のループの中で回り続け、`step` が戻らない。テストと自己検査は、引く回数に上限を持つ乱数（`selfcheck::Capped`）を使い、上限を超えるとメッセージ付きで panic する。上限はテストの値（10,000 枚）と、自己検査の値（打ち切りのターン数 + 2 に `DECK_CAP` を掛けた数）で、エンジンの決まりではない。ターンを進めるテストの補助（`until`）も、50 手で失敗する。この上限が終わらない対局を捕まえるのは、引き続ける間だけである（PR 16 の第2回のレビューの S6）。引かずに回り続ける対局は、基本セットの単位で入れたエンジンの決まり（`docs/rules/turn-structure.md` の A1）で `step` が2ターン以内に戻るようになり、自己検査の打ち切りのターン数が捕まえる。テストのビルドでは、実行のループの1回の実行が 10,000 回回っても呼び出し側への決定に届かなければ、メッセージ付きで panic する（`frame.rs` の `TEST_PASSES`）。A1 が働かない、Attack のループが相手を何度も回る、といった引かずに回り続ける誤りは、テストを止めずに失敗させる。全部のテストは上限 500 でも通った（`TEST_PASSES` を 500 にして `cargo test --locked --lib` を1回）。release のビルドの自己検査には入らない。
  - 植えた誤りを1つずつ入れて `cd engine && cargo test --locked --lib` を実行し、戻した。どれも1つ以上のテストが落ち、実行は通常と同じ約 20 秒で終わった。結果の一覧は PR 16 の本文にある。新しいテストが見つけたエンジンの誤りはない。
- 確かめていないこと: 窓に候補がある時の決定と解決（受け入れるカードに窓の源がない）。Possession のターンの操る人への見え方。観測、サンプリング、ログからの再生、まとめて進める環境（この単位の範囲の外）。

## 実行のループの単位で決めたこと

- 候補のない窓は、Stop も出さずに閉じ、決定にならない（`docs/rules/turn-structure.md` の W7）。`Option<Source>` の答えの候補は、窓そのものから数える（`Among` を `Window` にした）。
- フェイズの決定は、答えた時に次のフェイズを積む。決定の種類は `Asker::Turn(フェイズ)` で、番号はフェイズの決定が 0、窓が 1、Way の選択が 2 である。
- エンジンのフレームを足した: `SetPhase`、`UseAction`、`Pay`、`PlayAll`、`NextPlay`、`CleanupDiscard`、`Fire`。まとめて出すモードは `PlayAll` が1枚ずつ使って自分を積み直すので、何枚出してもスタックは1段で済む。
- 使用が終わると（`NextPlay` で残りの回数が 0 の時）、場の記録の使用中の印を外す。外さないと、記録が数に落ちない（PR 15 のレビューの FOR THE NEXT UNIT の5）。
- 引く手順は、山札が足りず捨て札に札がある時、先にシャッフルしてシャッフルの窓を開き、窓の後でもう一度動く。何枚かを一度に捨てる手順と廃棄する手順は、動かした後に選択を消す（同 FOR THE NEXT UNIT の4）。
- 最初のターンは P0 が行う。ルールブックは最初のプレイヤーを無作為に選ぶ（Dominion2nd の PDF 4 ページ目）。席の割り当てを呼び出し側の乱数で行えば、同じになる。
- 準備は、王国の山が 10 より少ない王国も受け入れる。ルールブックは王国の山を 10 とする（Dominion2nd の PDF 3 ページ目）が、ループが動かす王国カードは5種しかない。自己検査の王国は、その5種の空でない部分集合である。
- 保留効果は、登録した順に表に入る。前は `Steps::flush` が逆順に入れていた（第3回のレビューの KERNEL UNIT INPUT の5）。
- `KingdomRule::generate` は `Result` を返す。`RatedKingdom` は、Q-0001 が答えられるまで `SetupError::RuleUnknown` を返す。`SetupError` に `NotRunYet`、`NotALandscape`、`Duplicate`、`RuleUnknown` を足した。
- `zones.rs` に、ループと自己検査のための読み取りを足した: `add_pile`、`in_supply`、`empty_supply_piles`、`owned`、`records`、`violation`、`Played` の読み取り。移動の振る舞いは変えていない。
- `engine/src/lib.rs` の `dead_code` と `unused_variables` の許可は残した。外すと、この単位の範囲の外のカードのファイルで、使わないフックの引数が警告になる。

## 観測、サンプリング、ログ（観測の単位）

観測の単位（ブランチ `m1/observe`）で、`observe.rs` と `log.rs` の中身を書き、検査の `obscheck.rs` と例 `examples/obscheck.rs` を足した。`examples/caller.rs` は最後まで動き、CI でも動かす。

### 見えるもの

`State::observe(viewer)` が見る側（viewer）に見せるものを、事実ごとに書く。ページは、断りがなければ Dominion2nd の PDF のページである。どの事実にも、観測がそれを持つことを確かめるテストが `engine/src/observe.rs` にある。

| 事実 | 観測 | 出典か仮定 |
|---|---|---|
| 自分の手札の中身 | 見える | 自分の札（前提） |
| 各プレイヤーの手札の枚数 | 見える | p.9 |
| 各捨て札の一番上 | 見える | p.9 |
| 場の札と廃棄置き場 | 見える | p.8、p.9 |
| Supply | 見える | p.3（表向きの山） |
| 表向きに脇に置いた札、酒場マット、Possession のターンに脇に置いた廃棄の札 | 見える | p.8（脇は表向き）、p.9 |
| 自分の山札の枚数 | 見える | p.9（自分の山札は数えてよい） |
| 相手の山札の枚数、両方の捨て札の枚数 | 見える | 仮定。p.9 はこれらを数えることを許さないが、移動した枚数はどれも公開なので、覚えていれば分かる。Q-0012 |
| 自分の山札と捨て札の中身（種類ごとの枚数） | 見える | 仮定（全部を覚えている）。p.9 は自分の捨て札を調べることを許さないが、入った札は全部本人が見た。Q-0012 |
| 山札の位置の札 | 見た人だけに見える | p.8（見るのは本人だけ、公開は全員） |
| 山札の位置を誰が見たか | 両方に見える | 見る、公開するカードを使ったことは公開（p.8） |
| シャッフルで固定され、誰も見ていない山札の位置 | どちらにも見えない。持ち主には、そうした位置の種類ごとの枚数だけが分かる | p.8（シャッフルした札を下に置く）、`zones.rs` |
| 相手の手札と捨て札の中身 | 見た印が証明する札と、残りの枚数だけ | p.9（手札と捨て札の中身は非公開）。印は証明できることの下限（`zones.rs`） |
| 相手の山札の、見る側が見ていない位置と未知の部分 | 見えない | p.9 |
| 相手が見ただけの位置 | 札は見えない。見たことは見える | p.8 |
| Possession のターンに操る相手の手札 | 見える | Dominion-Alchemy-Rules p.5 |
| ターン、フェイズ、Action と Buy とコインの数、トークン、State、保留効果、追加ターンの列、ランドスケープ、Boon と Hex の山、結果 | 見える | これらを変える出来事（札を使う、得る、捨てる）はどれも公開（p.8、p.9） |
| 止まった決定（誰が、誰のために、何の決定か） | 両方に見える | 仮定。Q-0012 |
| 合法手 | 決めるプレイヤーだけに見える | 合法手は手札を映す |
| 相手が選んでいる途中の札（`selected`） | 見えない。相手のターンを操る時は見える | p.7（何枚かを一度に捨てる時、見せるのは一番上だけ） |
| フレームが持つ札（Library が引いたばかりの札） | 持ち主と、持ち主のターンを操る人だけに見える | p.13、p.9。統合の単位の表（「フレームが持つ札と二つの世界の検査」） |

### 観測の形

`Observation` は、見えないものを抜いた `State`（`masked`）と、次のものを持つ。大きさは観測の単位で 5,864 バイト、マージした木と統合の単位で 5,866 バイトである。

- `unknown`: 相手の札のうち、手札、捨て札、山札のどこにあるかが見る側に分からないもの（種類ごとの枚数）。手札と捨て札から印の分を引いたものと、見る側が見ていない山札の位置と、山札の未知の部分の合計である。これは公開の出来事だけで決まる。相手の手札、山札、捨て札を合わせた中身は、出入りが全部公開なので見る側に分かり、`unknown` はそこから印と見た位置を引いた残りだからである。
- `hidden_hand` と `hidden_discard`: そのうち手札と捨て札にある枚数。
- `own_unseen`: 自分の山札のうち、自分が見ていない位置（シャッフルで固定された位置）の種類ごとの枚数。
- `unreached`: 見る側の知らない札を名指しうるのに隠さなかったフレームの欄の数（統合の単位。「フレームが持つ札と二つの世界の検査」）。

`masked` では、相手の手札と捨て札は印の分だけ、相手の `selected` は空、相手の山札の未知の部分は空になり、見る側が見ていない山札の位置は、誰が見たかを残して種類を番号 0 に置き換える。読む側は `size`、`known`、`deck_position`、`unknown` で読み、置き換えた種類を読まない。`step` は `State` しか受け取らず、`masked` は外から読めないので、観測を進めることはできない（`observe.rs` の `compile_fail` の文書テスト）。数値の符号化は、まとめて進める環境の単位が持つので、`encode` と `FEATURES` は外した。

### サンプリングの「一様」の意味

`Observation::determinize(chance)` は、`unknown` の札を1枚ずつ区別できる札とみなし、一様な順で、相手の手札の空き、捨て札の空き、見る側が見ていない山札の位置（上から）、山札の未知の部分へ配る。自分の見ていない位置には、`own_unseen` を一様な順で配る。観測と矛盾しない配り方は、札を区別した時、どれも同じ確率になる。1枚配るたびに、`Chance::card` に残りの札を聞く（`DrawKind::Deck`）。

サンプルが無視する知識は2つある。相手の過去の選択から推せること（範囲の外）と、公開された偶然の結果（`Chance` が捨て札の一番上に選んだ札）が、配り方ごとにどれだけ起きやすいかである。本当の事後分布なら、どちらにも重みを付ける。

### ログと再生

- `Event` は、選択（`Choice`）、山札の札（`Drew`）、捨て札の一番上（`Top`）、Boon と Hex（`Fate`）である。`Chance::card` は `DrawEvent::kind`（`DrawKind::Deck` と `DrawKind::Top`）で2つを分けて聞く。`Script` は、一番上を聞かれた時に山札の札を答えず、`Mismatch::Event` にする。
- `Drew` と `Top` は札を持たなくてよい（`card: None`）。札のない出来事は、そこで札が決まったことだけを言い、`Script` は別の乱数（`fallback_seed`）で答える。別の乱数は、ログにある結果でも毎回1回進める。そのため、シード `s` の乱数で記録したログは、`fallback_seed` が `s` なら、どの結果を抜いても同じ対局に戻る。別のシードでは、ほぼ最後まで届かない。PR 18 のレビュー役が、引きの3つに1つの札を抜き、別のシードで再生した 2,000 局は、1 局も最後まで届かなかった。止まった所は、ログの札が埋めた山札にない（`Mismatch::Draw`）が 1,492 局、選択が合法でなくなった（`Mismatch::Choice`）が 473 局、出来事の種類が合わない（`Mismatch::Event`）が 35 局だった（レビュー役の追跡しないテスト、シード 70000 から 71999）。この単位の数は下の「確かめたこと」にある。
- 前の形の `GameLog::unlogged_draws` と `Script::with_fallback` は外した。痕跡なしに抜けた引きは、同じプレイヤーの次の引きと区別できない。人の対局のログは、再生の前に、相手の見えない引き1枚ごとに `Drew` を1つ置き、その札を後の公開の出来事（使った札、捨て札の一番上、公開）から埋める必要がある。別の乱数で埋めると、上のとおり、ログにある札を山札が持たずに止まる。別の乱数は、シードで記録したログを、札を抜いても再生できるようにするだけである。サイトのログを読む道具は後の作業である。
- `replay` は、最初に合わないところを、`events` の中の位置で返す。ログの札がその時点の山札にない（`Mismatch::Draw`）、出来事の種類、プレイヤー、決める人が違う（`Event`）、選択が合法でない（`Choice`）、ログと対局の長さが違う（`Length`）。
- 乱数の源は `DrawEvent::kind` を新しく読めるが、`Rng` は読まない。同じシードの対局は前と同じになる（下の自己検査の数）。

### 確かめたこと

数はどれも1回の実行の出力で、コマンドを添える。テストはシードを固定しているので、同じ結果になる。

- 往復: `cd engine && cargo run --release --locked --example obscheck -- 1500 5 2000 20261216 1000` を HEAD 2f4ae8a で1回実行した。Uniform と Greedy で 1,500 局ずつ、合わせて 3,000 局を最後まで進めた。毎手、両方の見る側について、観測から determinize した状態の census が準備の数と等しいこと、区画の不変条件を破らないこと、その状態の観測がもとの観測と等しいことを確かめた。見る側自身の決定点では、決定と合法手も本物と比べた。出力は `obscheck agent=Uniform games=1500 capped=0 steps=711402 round_trips=1425804 at_own_decision=711402 failures=0 panics=0` と `obscheck agent=Greedy games=1500 capped=0 steps=292244 round_trips=587488 at_own_decision=292244 failures=0 panics=0` である。
- サンプルの対局: 同じ実行で、1局につき乱数で選んだ 5 か所の決定点から、決めるプレイヤーの観測を determinize した状態を最後まで進め、毎手 census と不変条件を確かめた。始めの状態の観測が、もとの観測と等しいことも確かめた。Greedy の短い対局では、選んだ位置に届かないものがある。出力は `playouts from determinized states=7500 steps=3098329 capped=0` と `playouts from determinized states=7094 steps=2885628 capped=0` で、合わせて 14,594 回、panic と失敗は上の行の 0 に入る。
- ログ: 同じ実行で、3,000 局の全部を記録して再生し、最後の状態が等しかった。3 つに 1 つの引きの札を抜いたログも、全部が等しかった。出力は `replays=1500 equal=1500 partial_replays=1500 partial_equal=1500` で、Uniform と Greedy で同じだった。抜いた札を別のシードで埋めた再生は、止まった所を3種類とも数える。レビューの後の HEAD で同じコマンドを1回実行し、`other_seed equal=0 stopped_at_draw=1276 stopped_at_choice=196 stopped_at_event=28 otherwise=0`（Uniform）と `other_seed equal=0 stopped_at_draw=747 stopped_at_choice=753 stopped_at_event=0 otherwise=0`（Greedy）を出した。3,000 局のどれも最後まで届かなかった。書き換えた札、種類の違う出来事、合わない選択、長さの違うログを位置つきで報告することは、`log.rs` のテストが確かめる。
- 二つの世界（漏れがないこと）: 各組は王国、ルール、見る側を共有し、両方の世界で同じ手を選ぶ。見る側の札は両方の世界に共通の乱数から、相手の山札の札は世界ごとの乱数から来るので、相手の手札と山札の並びが違う。相手の手は、両方の世界で合法なものから選ぶ。相手の捨て札の一番上は、捨てた札の中で最も小さい種類にした（比べられる手数を延ばすため）。`obscheck.rs` の `visible` が `observe` を使わずに本物の状態から読む見える区画が等しい間、観測が等しいことを確かめ、最初に違った所で観測も違うことを確かめる。ターン、トークン、保留効果などの公開の数（`counter_differing`）は、区画とは別に読む。これらは公開の出来事でしか変わらないので、見える区画が等しい間に1つでも違えば、隠れた札が公開の数に入ったことになり、検査はその数の名前を挙げて落ちる（下の植えた誤りで確かめた）。レビューの前は、こうした違いを「見る側に見分けられる違い」として数え、落ちなかった。テスト `two_worlds_the_viewer_cannot_tell_apart_observe_the_same` は `two_worlds pairs=1200 compared=252348 equal=252348 told_apart=1033 observations_differ=1033 finished=167` を出した（`cd engine && cargo test --locked -- --nocapture two_worlds_the_viewer`）。上の例の実行では `two_worlds pairs=2000 compared=433315 equal=433315 told_apart=1728 observations_differ=1728 finished=272` だった。公開の数を別に読むようにした後も、同じコマンドは同じ数と `counters_differ=0` を出した。比べた手は、3 種類の決定（Action、財宝、購入）を、見る側が決める時と相手が決める時の両方で通り、12 種のカードの全部が選択に出た（テストが 1,000 回と 100 回を下限に確かめ、出力の `kinds` と `cards` の行が数を出す）。
- 一つの観測から引いた二つの世界: `obscheck.rs` の `sampled_worlds` は、対局を 0 から 159 手のどこかまで進め、一方の観測を2つのシードで determinize し、どちらの観測ももとの観測と等しいことを確かめてから、2つを上と同じやり方で進める（PR 18 のレビュー役のテストを取り込んだ）。相手の隠れた札、相手の見ていない位置、自分の見ていない位置が、初めから配り分けられている。`cd engine && ./target/release/examples/obscheck 1500 5 2000 20261216 1000` は `sampled_worlds pairs=1962 differ_at_start=1723 compared=366433 equal=366433 told_apart=1577 observations_differ=1577 counters_differ=0 finished=385` を出した（1回）。終わった対局で止まった組は数えない（2,000 組のうち 38 組）。テスト `two_samples_of_one_observation_observe_the_same_until_the_viewer_can_tell_them_apart` は 300 組で同じことを確かめる。
- 観測の読み手が全部の札を数えること: 往復の検査は、毎手、両方の見る側について、`known` が区画に置く札と `unknown` が置かない札の和が種類ごとに準備の数と等しいこと、置かない札の数が、相手の手札、山札、捨て札で `size` が数えて `known` が置かない場所の数と等しいことを確かめる（レビュー役の恒等式を取り込んだ）。Possession の廃棄の札を読む `Zone` はまだなく、今のカードでは出ないので、この式に入れていない。
- 何も隠さないこと: 上の表の事実ごとに、観測がそれを持つことを確かめるテストが `observe.rs` にある（名前は `the_` で始まり、事実を言う）。相手の手札と捨て札の枚数に隠れた札が入ること（`the_size_of_the_other_player_s_hand_and_discard_pile_counts_their_hidden_cards`）、相手が選んでいる途中の札が見えず、持ち主と、そのターンを操る見る側には見えること（`the_other_player_s_selection_is_hidden_unless_the_viewer_controls_the_turn`）、相手だけが見た位置の札が見えないこと（`a_position_only_the_other_player_looked_at_hides_its_card`）は、レビューの後に足した。相手が手札を見せた時と、違う札を使った時に観測が変わることも確かめる（`the_observation_changes_when_the_viewer_learns_something`）。シャッフルで固定された位置は、両方のプレイヤーに見えない（`a_position_a_shuffle_fixed_is_unknown_to_both_players`）。
- 一様であること: テスト `determinize_deals_every_consistent_assignment_uniformly` は、相手の手札、捨て札、固定された山札の位置、山札の未知の部分、自分の固定された位置のどれにも隠れた札があり、相手の手札に印のある札が、相手の山札に見る側が見た位置がある小さな対局で、観測が許す配り方を全部数え上げ、札を区別した時の確率を求める。固定したシードで 120,000 回 determinize し、`uniform deals: 16 allowed, 16 seen over 120000 determinizations` を出した。16 通りの全部が出て、どれも期待値から標準偏差の 5 倍以内にあり、許されない配り方は1回も出なかった。正しい実装がこのテストに落ちる確率は、正規近似で1つの数あたり 5.7e-7、和の上界で 16 × 5.7e-7 = 9.1e-6 以下である（計算、シードの選び方についての値）。許される配り方の一覧は、観測の `unknown` などから数える。テスト `the_deals_allowed_are_the_completions_that_observe_the_same` は、本物の状態から候補の状態を全部作り、観測が等しくなるものを集め、一覧と確率が一致することを確かめる。
- 乱数のシードの対局が前と同じこと: `cd engine && cargo run --release --locked --example selfcheck -- 50000 1000 20261216 1000` と、シードを 4242 にした同じコマンドを、分岐点 925a82f と HEAD 2f4ae8a で1回ずつ実行した。`seconds` と load average の行を除く 18 行が、`diff` で全部同じだった。分岐点の行は、PR 16 の作業者とレビュー役の報告の行と同じである。
- 植えた誤り: 9 つを1つずつ、追跡しない写しに入れて `cargo test --locked --lib` を HEAD 2f4ae8a で実行した。どれも1つ以上のテストが落ちた。下のテストの名前は、その時の PR 18 の本文（PR の編集の履歴に残る）が挙げたものから1つずつ選んだ。
  - 相手の本当の手札を写す: `two_worlds_the_viewer_cannot_tell_apart_observe_the_same`
  - 相手の本当の捨て札を写す: `two_worlds_the_viewer_cannot_tell_apart_observe_the_same`
  - 誰も見ていない山札の位置の札を見せる: `a_position_a_shuffle_fixed_is_unknown_to_both_players`
  - 公開の捨て札の一番上を隠す: `the_top_of_each_discard_pile`
  - 見る側の手札を隠す: `the_viewer_s_own_hand_in_full`
  - 見る側が知っている札を相手の手札に配る: 本文は次の誤りと合わせて `determinize_deals_every_consistent_assignment_uniformly` と `determinize_keeps_every_card_the_viewer_knows_in_place` を挙げ、どちらの誤りでどちらが落ちたかを書いていない。
  - determinize が相手の手札の印を無視する: 前の行と同じ2つのテスト。どちらで落ちたかの記録はない。
  - 捨て札の一番上を聞かれた所で、山札から引いた札を答える（`Script`）: `a_draw_where_a_top_card_was_asked_is_reported`
  - 再生が食い違いを無視する: `a_changed_draw_is_reported_at_its_position`
- PR 18 のレビュー役は 36 を植え、どのテストも落ちないものが5つあった（相手の選んでいる途中の札を隠さない、相手だけが見た位置の札を見せる、determinize が見る側の見た位置に配る、determinize が相手の手札の印を消す、相手の手札の枚数が隠れた札を数えない）。公開の数を隠れた札から決める誤りは、二つの世界のテストを床の数で落としただけだった。レビューの後、この6つを1つずつ入れて `cargo test --locked --lib` を実行し、どれも1つ以上のテストが落ちた（作業者は 31b37f7 で、2回目のレビュー役は 423e388 で実行した）。下のテストの名前は、2回目のレビュー役の出力から1つずつ選んだ。
  - 相手の選んでいる途中の札を隠さない: `the_other_player_s_selection_is_hidden_unless_the_viewer_controls_the_turn`
  - 相手だけが見た位置の札を見せる: `a_position_only_the_other_player_looked_at_hides_its_card`
  - determinize が見る側の見た位置に配る: `determinize_deals_every_consistent_assignment_uniformly`
  - determinize が相手の手札の印を消す: `determinize_keeps_every_card_the_viewer_knows_in_place`
  - 相手の手札の枚数が隠れた札を数えない: `the_size_of_the_other_player_s_hand_and_discard_pile_counts_their_hidden_cards`
  - ターンを始めるコードが公開の数 `tokens` を手札から決める: `two_worlds_the_viewer_cannot_tell_apart_observe_the_same`（数の名前を挙げて落ちた）
- 大きさと時間（暫定）: `Observation` は 5,864 バイトである（`cd engine && cargo test --locked -- --nocapture sizes`）。共有のマシン（Apple M4 Max）で `cd engine && cargo run --release --locked --example speed -- 10000 10000000 1000000` を HEAD 2f4ae8a で1回実行した。最初の対局の 200 手目の状態について、観測 1 回は 100 万回で 283.9 ns、determinize 1 回は 100 万回で 245.3 ns だった。直前と直後の 1 分の load average は 3.41 と 3.30（`sysctl -n vm.loadavg`）。ほかの測定とは比べていない。

### 決めたことと限界

- 止まった決定の種類は、両方に見える。`Rules::auto_single` が有効だと、相手の決定があること自体が手札を映す（Action の決定があれば、手札に Action がある）。これはルールではなくエンジンの決まりから来る。二つの世界の検査は、決定の違いを見る側に見える違いとして扱う。まとめて進める環境の単位が、相手の決定点で観測を作るかを決める。
- 観測の単位では、フレームのスタックをそのまま写した。届くフレームは相手の決定の間に見る側の知らない札を持たない、という前提（F6）による。マージした木で Library の `Skip` がこの前提を破り、二つの世界の検査が予測どおりに落ちた。統合の単位で、フレームが欄ごとに見せる相手を宣言する形に替えた（下の「フレームが持つ札と二つの世界の検査（統合の単位）」）。
- 印は、相手が証明できることの下限である。シャッフルは、相手が捨て札について知っていたことを未知に戻す（区画の単位の「待てるもの」）。そのため、覚えていれば分かることを観測が持たないことがある。漏れはない。
- 自分の山札の、シャッフルで固定された位置が何回かのシャッフルにまたがる時、どの位置がどの回のものかは区別しない（エンジンが持たない）。今のカードでは、固定された位置は同じ引きの中で全部引かれ、決定点に残らない。
- Possession のターンに操る人が相手の手札を見ることは、観測が直接決める。区画の印は、ターンの始めの手札に付かない。
- 二つの世界の検査の「見えるもの」（`obscheck.rs` の `visible`）は、観測の単位の 12 種のカードには足りた。公開される偶然の結果が捨て札の一番上だけだったからである。基本セットでは足りず、統合の単位が、手順から公開の出来事を読む形を足した（下の節）。

## 基本セットの単位で確かめたこと

基本セットの単位（ブランチ `m1/base-set`、PR 17）で、基本セットの王国カード 26 種を全部動かした。準備は 26 種を受け入れ、ほかのカードを名指しして拒む。`cd engine && cargo test --locked --lib setup_refuses_every_card -- --nocapture` は `accepted at setup: 26 kingdom cards; refused: 15 cards` と表示した。`turn.rs` に残る `todo!()` は 14 個で、どれも試金石のカードを待つ（Event の購入、Debt、Way、酒場マットの札、ランドスケープと State の源、Reckless、Royal Carriage、Band of Misfits、Way of the Mouse、Overlord、Boon、Hex、State）。`card.rs` には残っていない。

- 自己検査: 王国は 26 種から 10 種を一様に選ぶ。`cd engine && cargo run --release --locked --example selfcheck -- 100000 2000 20261216 1000` を HEAD 6f3e2c7 で1回実行した（release でビルドした同じ例を直接動かした）。下の数はこの時のもので、集合の選択を直した後の数は「PR 17 のレビューの後で直したこと」にある。
  - Uniform: 100,000 局。`step` は 51,525,883 回、2つ以上の手がある決定は 39,624,299 回。打ち切り 0、panic 0、census の不一致 0、不変条件の破れ 0。
  - Greedy: 100,000 局。`step` は 38,707,223 回、決定は 27,322,350 回。打ち切り 0、panic 0、census の不一致 0、不変条件の破れ 0。
  - カードごとの使用（Uniform、Greedy の順）の最小は、Artisan の 7,339 と 249,544 で、どのカードも少なくとも一方で 1,000 回を超えた。Gardens は使えるカードではないので数に出ない。全部の数は PR 17 の本文と、同じコマンドの出力の `plays` の行にある。
  - 決定の種類ごとの数は、出力の `decision_kinds` の行にある。基本セットの決定は、フェイズの決定（Action、Treasure、Buy）、窓（Action フェイズの Attack の窓、Treasure フェイズの Silver の窓）と、カード 16 種の 20 の止まった位置である（`decision_kinds` の行の `カード名/位置` を数えた。PR 17 のレビュー A も同じ数を数えた）。
  - 再生: 2,000 局（`auto_single` の有効と無効が半分ずつ）のすべてで、シードと記録した手から再生した最後の状態が元と等しかった（`replay games=2000 replays_equal=2000 copies_independent=2000`）。
- 準備の上限と測った最大（同じ実行の `maxima` の行。Uniform、Greedy の順）:
  - フレームの積み: 導いた上限は王国によって違い、最大は 27。測った最大は 9 と 11。自己検査は毎手、その王国の上限と比べ、超えた手はなかった（不変条件の破れ 0）。
  - 保留効果: 上限 2（Merchant のある王国）、測った最大 1。Merchant の効果はそのターンの間だけなので、同時に持つのは手番の人だけである。
  - 固定される場の記録: 上限は王国によって違い、最大は 61。測った最大は 6 と 9 で、対局の終わりにその王国の上限と比べた。生きている記録の最大は 18 と 28。
  - 山札の長さの最大は 95 と 106、1局の札の総数は 270（基本の山 150、初期の山札 20、王国の山 100）。どれも `DECK_CAP` の 320 より小さい。
  - 深さの見本（最も深い使用ではない）: テスト `depth_samples_stay_within_the_derived_bounds` は、Throne Room で Throne Room を使って2枚の Militia をそれぞれ2回使い、4回とも Moat で答える対局と、Library で引いた札を全部脇に置く対局を動かす。`cd engine && cargo test --locked --lib depth_samples -- --nocapture` は、上限（スタック 17、保留効果 0、固定 31）に対し、前者で `stack: 9`、`pinned: 4`、後者で `stack: 5`、`pinned: 1` と表示した。最も深い使用は、下の「PR 17 のレビューの後で直したこと」の連鎖のテストが測る。
  - 準備はどの基本セットの王国も上限で拒まない。最も深い王国（Throne Room、Vassal、Merchant、Moat、Militia、Bandit、Sentry、Poacher、Market、Library）の上限は `worst kingdom bounds: stack 27 pending 2 pinned 61` と表示され、容量の 96、24、64 より小さい（テスト `no_kingdom_of_the_base_set_is_refused_for_a_bound`）。
- ルールのテスト: 26 種の各カードのファイルに、確かめたルールブックのページをコメントに書いたテストがある（合わせて 98 個。`grep -c '#\[test\]' engine/src/cards/dominion/*.rs`）。書いた順の効果、各決定の合法手と拒む手、見る、公開する、隠す札について誰が何を知るか、山札、捨て札、手札、Supply の山が空か足りない時を確かめる。カードをまたぐテストは、Throne Room を Throne Room、Militia、Library、Sentry、Vassal、Moat に使うもの、Moat を4つの Attack それぞれに見せる時と見せない時、手札や山札が空の相手への Attack、2枚の Merchant と最初の Silver、Vassal がアクションとアクションでない札をめくる時、Library の途中で山札が尽きる時、勝利点カードのない手札への Bureaucrat、財宝を 0、1、2 枚めくる Bandit、9、10、29 枚の Gardens である。
- 1つしか手のない決定のループ（A1）: テスト `a_game_of_forced_choices_returns_to_the_caller_and_replays` は、両方のプレイヤーの札が1枚もなく、Copper と Curse の山が空の対局で、`step` が毎回2ターン以内に戻り、同じ状態、乱数、手から再生すると等しい状態になることを確かめる。A1 を外した写しでは、このテストは 60 秒を超えて戻らなかった（`cargo test` の `has been running for over 60 seconds` の表示を見て止めた。1回）。PR 17 のレビューの後、テストのビルドの実行のループの回数の上限で、A1 が働かない写しでもこのテストは止まらずに失敗する（下の「PR 17 のレビューの後で直したこと」の植えた誤り）。
- PR 16 の第2回のレビューの提案 S1 から S6: S1 はテスト `coins_and_buys_left_after_a_purchase_are_gone_at_the_next_turn`、S2 はテスト `the_turn_that_ends_the_game_draws_its_next_hand_and_runs_the_end_of_turn_window_first`、S3 はテスト `run_reports_each_check_that_fails`、S4 はテスト `replay_check_reports_an_unequal_replay_and_an_unequal_step`、S5 は `replay_check` の説明、S6 は「実行のループとターンで確かめたこと」の引く回数の上限の項に書いた。
- 速さ（暫定）: 共有のマシン（Apple M4 Max、16 コア）で、`cd engine && ./target/release/examples/speed 10000 10000000`（`cargo build --release --locked --example speed` でビルド）を HEAD 6f3e2c7 で1回実行した。直前と直後の 1 分の load average は 4.49 と 4.29（`sysctl -n vm.loadavg`）。前の単位と同じ5種の王国で、10,000 局、3,609,448 回の決定を 3.842 秒で進めた（1秒あたり 2,603 局、939,447 回の決定）。5,734 バイトの状態の複製は、1,000 万回で 0.562 秒、1回 56.2 ns だった。決定の数は前の単位の行と同じなので、同じ仕事を測った。どれも1回の測定で、ほかの測定とは比べていない。
- 確かめていないこと: 観測とサンプリング、ログからの再生、まとめて進める環境（別の単位）。酒場マット、ランドスケープ、State の源の解決。場に残る札。Possession のターンの操る人。3人以上の Attack のループ（2人戦だけを扱う）。

## 基本セットの単位で決めたこと

- 窓の源の解決（`turn.rs` の `fire`）: 窓が選んだ源を、窓の下のフレームから `Fired` を作って解決する。手札と場の札のトリガーは、窓が候補に挙げたトリガー（`Window::card_trigger`、同じ時点で札のある区画の最初のもの）を動かす。保留効果は1つ分を表から取り（`Pending::take_one`）、その `later` のフレームに `Fired` を渡す。酒場マットの札、ランドスケープ、State の源は試金石の単位の `todo!()` で、準備がそれらを持つカードを拒むので届かない。
- Attack の相手のループ（`card.rs` の `EachOther::resume`）: 攻撃した人の左から順に、この使用で影響を受けない印のない相手の `Victim::hit` を動かす。2人戦なので相手は1人で、ループの残りを積むことはない。印は使用ごとに消す（`turn.rs` の `plan_play` が `Zones::clear_unaffected` を呼ぶ）。Throne Room で2回使われた Attack の2回目には、1回目の印が効かない（推論、Q-0013）。
- 1つしか手のない決定のループ（`docs/rules/turn-structure.md` の A1）: 決定を1つも返さなかったターンの次のターンでは、最初の決定を手が1つでも返す。統括の裁定に従った。`Turn` に2つの印を足した。状態だけで決まるので、再生は変わらない。
- 何枚かを一度に動かす手順の窓（同 W8）: その時点で働きうるものが対局にある時だけ、札ごとの窓を開く（`turn.rs` の `listens`）。基本セットには捨てる時と廃棄する時に働くものがないので、Cellar が何枚捨ててもフレームは増えない。
- 準備の3つの上限（容量の表）: `RUNS` の行に、フックが書くフレームの数（`plan`、テストがフックを動かして数える）、続きが積むフレームの数（`cont`、行のコメントに導き方）、窓で解決された時に書くフレームの数（`fires`）を持たせた。別の札を使う種類は、札1枚ごとに、フレームの積みに1段、固定される場の記録に3つを足す。保留効果の上限は `later` の変種の数にプレイヤーの数を掛ける。`later` の数は `frames!` が数えるので、手で数えない。
- 自己検査: 王国は 26 種から 10 種を一様に選ぶ（Dominion2nd の PDF 3 ページ目の 10 山）。得点の数え直しに Gardens を入れた。使用の数の確認は、手から数えた数と、エンジンの使用の数にスタックがまだ負っている使用（Throne Room の2回目、まとめて出すモードがまだ出していない財宝）を足した数を比べる。確認の関数を差し替えられるようにし、`run` が各確認を呼んで数えることと、`replay_check` が等しくない再生と等しくない1手を報告することをテストした（PR 16 の第2回のレビューの S3、S4）。`replay_check` の説明に、確かめるのは1手が状態と乱数の関数であることで、写しの独立ではないと書いた（S5）。
- テストの道具（`selfcheck.rs` の `kit`）: カードのテストは、準備を通した対局で、手札、山札の上、山札の残り、捨て札を移動で並べる。手札と山札の上は山札を通して置くので、相手には見えない。区画の見た印は、テスト専用の読み取り（`Zones::seen_by`、`Zones::discard_top`）で確かめる。
- `zones.rs` に足したもの: `Played::unaffected`（読み取り）、`Zones::clear_unaffected`、テスト専用の `Zones::seen_by` と `Zones::discard_top`。移動の振る舞いは変えていない。`state.rs` と `chance.rs` は変えていない。

## PR 17 のレビューの後で直したこと

PR 17 の2つのレビュー（A はエンジンの道、上限、自己検査。B はカードとルールブック）の後の修正である。

- 集合の選択が最小に届かずに閉じる欠陥（レビュー B）: 前の `pick_legal` は、前に選んだ種類以上の種類を全部出し、それ以上の種類が残らなければ集合を閉じた。最も高い種類を先に選ぶと、最小より少ない枚数で閉じた。テスト `every_way_the_victim_picks_ends_with_three_cards`（Militia の相手の手札 Copper 2 枚、Silver、Estate、Duchy）と `every_way_of_picking_discards_one_card_per_empty_pile`（空の山 2 つの Poacher）は、合法手のどの並びでも決まった枚数を捨てることを確かめる。直す前の e9e6b3e では、それぞれ `left: (4, 1) right: (3, 2)` と `left: (2, 1) right: (1, 2)` で落ちた（`cargo test --locked --lib -- every_way` を1回）。直し方は G3 の項に書いた。前の振る舞いを書き留めていた2つのテスト（`militia_offers_the_hand_and_no_stop`、`poacher_discards_once_for_each_empty_pile_after_drawing`）は、Duchy を最初の選択として拒むように直した。
  - 性質のテスト `the_legal_lists_reach_each_set_of_allowed_size_once` は、本物の `pick_legal` と `apply_pick` を、ランダムな源（手札か捨て札、0 から 8 枚）、最小、最大、`allows` で動かす。`cargo test --locked --lib the_legal_lists_reach -- --nocapture` は `set picks: trials=3000 sets=9350 decisions=8540 sources_below_min=1515` と表示した（源の認められた札が最小より少ない試行が 1,515）。
  - 自己検査は、閉じた集合の枚数が実効の最小より少なければ、対局の終わりに失敗にする（`Steps::closed_set` が数え、`check_end` が報告する。テスト `the_end_check_reports_a_set_pick_closed_below_its_minimum`、`a_set_closed_below_its_minimum_is_counted_when_measuring`）。カードのテストの道具（`kit`）は、毎手これを確かめる。`kit::Game::every_end` は、あるカードの決定の合法手を全部たどった終わりの状態を返す。
  - `Selects` を実装する 77 枚のカードのファイルの中の型は 8 つで、最小が 0 より大きいのは Militia（`excess`）、Poacher（空の山の数と手札の少ない方）、Poverty（`excess`）、The Sky's Gift（手札と 3 の少ない方）、The Wind's Gift（手札と 2 の少ない方）の 5 つである。どれも最小が 2 以上になりうるので、前の `pick_legal` では早く閉じえた。Cellar、Chapel、The Sun's Gift は最小が 0 で、早く閉じることはない。`allows` を上書きする `Selects` はない。どれも同じ `pick_legal` を通るので、直しは全部に効く。基本セットの外のカードの振る舞いは確かめていない。
- まとめて出すモード（レビュー A）: 場の記録に空きがなく `Step::Play` が札を場に出せない時、前は `PlayAll` が同じ札を選び直して回り続けた。今は、その使用の下で待つ `PlayAll` を取り除き、財宝を手札に残して `step` が戻る（テスト `play_all_stops_when_no_in_play_record_is_free`。レビュー A と同じく、64 の記録を手で埋めた）。
- 回り続けるテストの失敗（レビュー A の植えた誤り 10 と 30）: テストのビルドでは、実行のループの1回の実行の回数に上限を置いた（「実行のループとターンで確かめたこと」の引く回数の上限の項）。
- 最も深い連鎖: テスト `the_deepest_chain_reaches_the_stack_bound` は、レビュー A が作った連鎖を、基本セットのアクション 23 種（Throne Room と Vassal を除く）それぞれを葉にして動かす。Throne Room が Vassal を使い、Vassal がめくった Throne Room を使い、これを 10 枚ずつ繰り返し、最後の Vassal が葉をめくる。Attack の葉には相手が Moat で答える。`cargo test --locked --lib the_deepest_chain -- --nocapture` は、Militia、Witch、Bandit、Bureaucrat で `stack 27/27`、ほかの葉で 24 から 26 の `/27`、固定される記録はどれも `21/61`、保留効果は Merchant で `1/2`、ほかで 0 と表示した。4つの Attack では測ったスタックが導いた上限と等しいことを、ほかでは上限以内であることを確かめる。
- ほかのテスト: Cellar のシャッフルのテストは選択を閉じ、捨て札にあった Gold と捨てた2枚が混ざることを確かめる。山札に残っていた札が捨てた札より先に引かれるテスト、ちょうど 4 枚の手札への Militia のテストを足した。自己検査の `run` が最初の手の前の状態を確かめること（`run_checks_the_first_state_before_any_step`）、打ち切った対局を数えること（`run_counts_the_games_stopped_at_the_turn_cap`）、測った最大が 0 より大きいこと（`selfcheck_runs_clean_for_both_agents`、`depth_samples_stay_within_the_derived_bounds`）を確かめる。
- 植えた誤り: 1つずつ HEAD の写しに植えて `cargo test --locked --lib` を1回ずつ走らせ、戻した（`git archive` の写しで、未追跡のスクリプト）。どれも 1 つ以上のテストが失敗し、どの実行も 22 秒以内に終わった。前の `pick_legal` は7つ（2つのカードのテスト、前の振る舞いを書き留めていた2つ、性質のテスト、自己検査の2つ）、Cellar が捨てる前に引く誤りは Cellar の2つ、Militia が 5 枚以上でだけ働く誤りは `militia_cuts_a_hand_of_four_to_three`、A1 が働かない誤りは `a_game_of_forced_choices_returns_to_the_caller_and_replays`、Attack のループが相手を何度も回る誤りは 24、最も深い王国でスタックの上限を1つ下げる誤りは `the_stack_bound_follows_the_deepest_kind` と `the_deepest_chain_reaches_the_stack_bound`、最初の手の前の確認を外す誤り、打ち切りを数えない誤り、測ったスタックや固定される記録をいつも 0 にする誤り、集合の大きさの確認を外す誤り、それを数えない誤り、まとめて出すモードが止まらない誤りも、それぞれのテストが落とした。
- 自己検査（修正の後）: 合法手の一覧が変わったので、上の 6f3e2c7 の行とは数が違う。`cd engine && ./target/release/examples/selfcheck 100000 2000 20261216 1000` を HEAD a97dbe8 で1回実行した。
  - `selfcheck agent=Uniform games=100000 steps=51550664 decisions=39629238 turns=11871586 capped=0 panics=0 census_failures=0 invariant_failures=0`
  - `selfcheck agent=Greedy games=100000 steps=38855106 decisions=27427153 turns=7169144 capped=0 panics=0 census_failures=0 invariant_failures=0`
  - `replay games=2000 replays_equal=2000 copies_independent=2000`
  - 使用の最小は Uniform で Artisan の 7,365、Greedy で Bandit の 150,924。決定の種類は前と同じ 16 種のカードの 20 の位置。`maxima` は Uniform で `stack=9 ... in_play_records=18 pinned_records=6 ... pending=1 ... deck=93 cards_in_game=270`、Greedy で `stack=11 ... in_play_records=28 pinned_records=11 ... pending=1 ... deck=104 cards_in_game=270`（上限は `stack_bound=27 pinned_bound=61 pending_bound=2`）。
- `state.rs` は `Rules::auto_single` の説明だけを変えた。`zones.rs` と `chance.rs` は変えていない。

## 観測の単位と基本セットの単位を合わせた木で確かめたこと

main（観測の単位、367235a）を `m1/base-set`（bbac226）にマージした木で、2つの単位の検査を初めて一緒に動かした。観測の検査（`obscheck.rs`）は王国を自己検査の `random_kingdom` から引くので、この木では基本セットの 26 種から 10 種を選んだ王国で動く。前の 12 種だけの王国では、検査を書き換えずには動かせない。数はどれも1回の実行の出力である。

- 通ったもの:
  - `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets` と `cargo fmt --check` は終了コード 0。`./check_mutations.sh` は `mutations: 28 of 28 rejected for the stated reason` を出した。
  - シードの対局は変わらない。`./target/release/examples/selfcheck 100000 2000 20261216 1000` と `selfcheck 50000 1000 4242 1000` を、この木と bbac226 の写し（`git archive`）で1回ずつ実行し、時間の行を除く 11 行ずつが `diff` で同じだった。シード 20261216 の行は「PR 17 のレビューの後で直したこと」の行と同じである。
  - 往復、サンプルの対局、ログ: `./target/release/examples/obscheck 1500 5 2000 20261216 1000` は `obscheck agent=Uniform games=1500 capped=0 steps=768786 round_trips=1540572 at_own_decision=768786 failures=0 panics=0` と `obscheck agent=Greedy games=1500 capped=0 steps=591386 round_trips=1185772 at_own_decision=591386 failures=0 panics=0`、`playouts from determinized states=7500 steps=3407535 capped=0` と `=7493 steps=3566035 capped=0`、両方で `replays=1500 equal=1500 partial_replays=1500 partial_equal=1500` を出した。
  - `./target/release/examples/caller` は最後まで動いた（`record and replay: 1172 events, equal final state, turns=123`）。
- 通らなかったもの: マージした時点で `cargo test --locked` の 4 つが落ちた。
  - ログの2つのテストは、どの対局にもない札として Moat を使っていた。Moat は基本セットで王国のカードになったので、この版のどの単位も動かさない Baron に替えた。
  - 二つの世界の2つのテスト（`two_worlds_the_viewer_cannot_tell_apart_observe_the_same`、`two_samples_of_one_observation_observe_the_same_until_the_viewer_can_tell_them_apart`）は、`selfcheck.rs` の `choose` で `index out of bounds: the len is 0 but the index is 0` の panic を起こす。release の例も、二つの世界に入った所で同じ panic で止まる。この木では CI が落ちる。
- 二つの世界が落ちる理由。`obscheck.rs` に、組を止める行と違った欄を出す行を一時的に足し（コミットしていない）、`two_worlds` と `sampled_worlds` を 3,000 組ずつ、シード 777 で1回実行して調べた。
  - 相手の決定で、二つの世界の合法手に共通の手がない（`two_worlds` で 75 組、`sampled_worlds` で 52 組）。Militia の相手が捨てる札がほとんどで、Bureaucrat の相手が戻す札、Poacher と Remodel の選択もある。手札が世界ごとに違うので起きる。組を同じ手で進めるという検査の前提が、相手にカードの決定があると成り立たない。そこまでの観測は等しかった。
  - 相手の Merchant の窓（`Treasure/1`、`auto_single` が無効の時）には Stop がないが、`other_choice` は Treasure フェイズで Stop を選ぶことがある（2つの検査を 1,200 組ずつ、シード 0x2_0bd5 で1回実行して 15 回。出力を読んだ 10 回は、どれも Merchant の窓だった）。
  - 上の2つの所で組を止めると、見える区画（`visible`）が等しいのに観測が違う手が出た。`two_worlds` で比べた 424,735 手のうち 78、`sampled_worlds` で 323,131 手のうち 53。131 のうち 130 は、見る側が使った Bandit（相手の山札の上2枚を公開する）か Bureaucrat（相手が勝利点カードを公開して戻すか、手札を全部公開する）の後で、違う欄は、相手の手札か捨て札（観測では印の分だけ）、その見た印、`unknown` だけだった。公開された札の印なので漏れではなく、`visible` がこの公開を持たないので検査が厳しすぎる（`visible` の説明が書いていたとおり）。
  - 残りの1つは漏れである。相手が Library で引いた Action を脇に置くかの決定（`Library/2`）で、観測の `masked` のフレームのスタックにある `Skip` が、引いた札の種類を持つ。見る側に分かるのは、それが Action であることまでである。上の「決めたことと限界」の Library の予測が起きた。
  - `Turn` の2つの印（A1）と、選んでいる途中の札（`selected`）で違った観測はなかった（`counters_differ=0`。違った欄に `turn` と `selected` はなかった）。
- 後の単位がすること: 相手の観測で Library の `Skip` の札を隠す。`visible` に Bandit と Bureaucrat の公開を足す。相手の手に共通の手がない組と、Stop のない窓の扱いを二つの世界の検査に入れる。それまで CI はこの木で落ちる。統合の単位がこれらをした（次の節）。

## フレームが持つ札と二つの世界の検査（統合の単位）

マージした木（f00ec26）の上で、統合の単位（ブランチ `m1/integration`、押す先は `m1/base-set`）が、観測を基本セットで正しくし、二つの世界の検査を基本セットの対局の終わりまで動くようにした。数はどれも、書き添えたコマンドの1回の実行の出力である。

### 前提を置き換えた

前の観測は、フレームのスタックをそのまま写した。届くフレームは、相手の決定の間に見る側の知らない札を持たない、という前提（F6）による。Library の `Skip` だけが例外で、準備で拒んでいた。マージした木では Library が動き、`Skip` は引いたばかりの札を持つので、相手の観測にその札が出た（マージの作業者が見つけた漏れ）。

今は前提を置かない。どのフレームの型も、札を名指すか札から決まる欄ごとに、誰が知ってよいかをコードで宣言する。観測はその宣言どおりに隠し、サンプリングは隠した欄を埋め戻す。

漏れの再現: テスト `the_card_library_drew_is_hidden_from_the_other_player`（`observe.rs`）は、P0 が Library で Village を引いた対局と Smithy を引いた対局で、P1 の観測が等しいことを確かめる。直す前のコミット 4959e7d（f00ec26 にこのテストだけを足した）で `cargo test --locked --lib the_card_library_drew` を1回実行すると、`assertion left == right failed: P1 did not see which Action was drawn` で落ち、2つの観測のスタックには `Skip { owner: Player(0), card: Slot(8) }` と `Skip { owner: Player(0), card: Slot(9) }` があった。直した後は通る。

### 仕組み

- `frame::Holds`: どのフレームの型にも要るトレイトで、札を一部のプレイヤーしか知らない欄を、1欄に1回、`frame::Hidden` に渡す。`frames!` はカードの止まる構造体ごとにそれを呼び、登録表（`registry!`）はカードごとに呼ぶ。宣言のない構造体はコンパイルできない。`EngineFrame` の実装は、変種と `Step` の変種の全部を、欄の名前を書いて照合するので、変種か欄を足すと、ここで宣言するまでコンパイルできない。
- `holds!`: カードのファイルで、止まる構造体の欄を1つずつ、3つのどれかとして書く。最初の並びは、型が全員に同じことを言う欄（`frame::Public` を実装する型。`Player`、`u8`、`bool`、使用を表す `Me`）。`cards` は、札を名指すか札から決まるが、全員が知る欄。`drawn` は、`owner` の欄のプレイヤーが引いたばかりの札で、書いた型を持つ。パターンが全部の欄を名指すので、欄を足すと宣言するまでコンパイルできない。`Slot` と `Cost` は `Public` を実装しないので、最初の並びに書くとコンパイルできない。基本セットの外のカードのファイルにも、コンパイルが通る宣言を書いた（下の「基本セットの外のカード」）。
- 観測（`observe.rs` の `Mask`）: `drawn` の欄を、持ち主でも持ち主のターンを操る人でもない見る側から隠す（種類を番号 0 に置き換える）。保留効果の `later` のフレームは、`frames!` が大きさ 0 に保つので札を持てない。
- 届かない欄（`Hidden::unreached`）: 見る側の知らない札を名指しうるが、準備が受け入れるカードの対局では決定の下に来ないフレームの欄。観測は隠さずに数え（`Observation::unreached`）、観測の検査は、往復のたびと二つの世界の各手で、数が 0 でなければ落ちる。テスト `a_frame_field_declared_unreached_is_counted_and_fails_the_round_trip`（`obscheck.rs`）は、届かない欄のある 15 のフレームを手で決定の下に置き、どれも 1 と数えられ往復が落ちること、届かない欄のない 6 つは数えられないことを確かめる。
- 決定点で届くフレーム（測った）: 追跡しない一時のテストで、10 種の王国を 3,000 局、2つの手の選び方と `auto_single` の両方で進め、決定ごとにスタックと保留効果のフレームの種類を数えた（`cargo test --release --locked --lib zz_scan -- --nocapture`、f00ec26 の上で1回）。`decisions 1242442` のうち、決定の下にあったのは `ActionPhase`、`Resolved`、`Playing`、`PlayAll`、`Treasures`、`Window`、`Step::DiscardAside`、Artisan の `PutBack` で、保留効果は Merchant の `FirstSilver` だけだった。`Deliver`、`Fire`、札を名指す `Step`、捨てる時の窓は一度もなかった。

コンパイラが拒むこと（1つずつ写しに入れて `cargo check --locked` を1回ずつ実行し、戻した。未追跡のスクリプト）:

- Library の `holds!` の行を消す: `error[E0277]: the trait bound library::Skip: Holds is not satisfied`
- `Skip` に欄を足し、宣言を変えない: `error: pattern requires .. due to inaccessible fields`（`holds!` のパターン）
- 引いた札を最初の並びに書く: `error[E0277]: the trait bound ids::Slot: Public is not satisfied`
- Mine の `cap` を最初の並びに書く: `error[E0277]: the trait bound ids::Cost: Public is not satisfied`
- `EngineFrame` の照合から `Pay` を外す: `error[E0004]: non-exhaustive patterns: &mut EngineFrame::Pay(_) not covered`

### 表

札を名指すか札から決まる欄ごとに、誰が知ってよいかを書く。ページは、断りがなければ Dominion2nd の PDF のページである。

| フレーム | 欄 | 知ってよい人 | 出典か仮定 |
|---|---|---|---|
| Library `Skip` | `card`（引いたばかりの Action） | 持ち主と、持ち主のターンを操る人 | Dominion2nd p.13（Library は札を1枚ずつ見て手札に入れるか脇に置く）、p.9（手札の中身は非公開）、Dominion-Alchemy-Rules p.5（操る人は手札を見る）。`drawn` |
| Vassal `PlayIt` | `card`（山札から表向きに捨てた札） | 全員 | p.14（Vassal）、`zones.rs` の `Move::DiscardFromDeck` は公開。`cards` |
| Mine `GainTreasure` | `cap`（廃棄した財宝のコスト + 3） | 全員 | p.8（廃棄置き場は表向き）。`cards` |
| Remodel `GainUpTo` | `cap`（廃棄した札のコスト + 2） | 全員 | p.8。`cards` |
| Throne Room `Choose`、Sentry `FateOf` と `Order`、各 Attack の `EachOther` | `me`、`attacker`（使った札） | 全員 | p.9（場の札は公開）。型 `Me` が `Public` |
| Sentry `FateOf` | `back`（戻した枚数）、`i` | 全員 | 廃棄と捨てるは公開（p.8）なので、残りが戻した数。型 `u8` |
| Militia `DiscardDown` | `excess`（手札 − 3） | 全員 | p.9（手札の枚数は公開）。型 `u8` |
| 基本セットのほかの止まる構造体 | `owner`、`victim` だけ | 全員 | プレイヤー |
| エンジン `Window` | `about` の `Moved(card)`（獲得、廃棄、1枚の捨て札の札） | 全員 | p.5（購入は獲得）、p.8 |
| エンジン `Window` | `when` が捨てる時の `Moved(card)` | 届かない（`unreached`） | 何枚かを一度に捨てる時の札は隠れる（p.7）。その窓は捨てる時に働く札がある時だけ開き、準備が受け入れる札にはない |
| エンジン `Window` | `used`（解決した手札と場の源） | 全員 | 手札の源は Moat だけで、解決で自分を公開する（p.13） |
| エンジン `Fire` | `Source::Card`（選んだ源の札） | 届かない | 窓が選んだ源は、すぐに解決する。決定を尋ねる源は基本セットにない |
| エンジン `Deliver` | `Outcome::card`（手順が動かした札） | 届かない | 次の `after` のフレームへすぐ渡る。間に開く窓に働くものが基本セットにない |
| エンジン `Step` | 札を名指す 14 の手順の `card` | 届かない | 計画したまま動いていない手順。決定の前に札を名指す手順を計画するカードは、準備が受け入れる札にない |
| エンジン `Pay` | 買った札 | 全員 | p.5 |
| エンジン `Playing`、`Resolved`、`NextPlay`、`ChooseWay` | `me` | 全員 | p.9 |
| 保留効果 | `player`、`when`、`count`、`hosts`、`frame` | 全員 | `later` のフレームは `frames!` が大きさ 0 に保つ。`hosts` は場の札 |

### 基本セットの外のカード

コンパイルが通る宣言を書いた。次のものは、そのカードを動かす単位が決め直す。

- Locusts の `GainCheaper::was`: 廃棄した札として `cards`（全員が知る）にした。山札の上から廃棄する時の公開を、カードを動かす時に確かめる。
- The Sun's Gift の `Arrange` と `Place` の `at`、`kept`: 見た札を戻す位置と枚数で、型 `u8` なので公開になる。見た札のうち捨てた枚数から決まるとして公開としたが、確かめていない。
- War の `Revealed` と Will-o'-Wisp の `Shown`: 公開の手順の結果を受け取る `after` のフレームで、結果は `Deliver` が運ぶ。`Deliver` の札は届かない欄なので、公開の時に働く札が入って、間に窓が開くようになったら決め直す。
- Ratcatcher と Royal Carriage（酒場マットの札）、手札の Reaction で自分を公開しないもの: 窓が選んだ源（`Fire` の `Source::Card`）を届かない欄にした。酒場の札は公開だが、源が決定を尋ねるカードが入る時に決め直す。窓の `used` も、手札の源が自分を公開しない時は隠す必要がある。
- `Step::Call`、`PlaySupply`、`Become`、`Inherit` の札: 計画したまま動いていない手順の札として届かない欄にした。
- 捨てる時に働くカード（基本セットにはない）: 何枚かを一度に捨てた時の札ごとの窓は、札を名指すので隠す必要がある。今は届かない欄である。
- Possession: 操る人は、持ち主と同じく `drawn` の欄を見る（`sees_as`）。Possession の廃棄の札を読む `Zone` はまだない（前の単位の記録）。

### サンプリング: 隠した欄を埋める

- `determinize` は、隠した `drawn` の欄を最初に配る。見る側の知らない札（`unknown`）のうち、宣言した型を持つ札から1枚を、札を区別して一様に選び、持ち主の手札の隠れた枚数の1枚として手札に入れ、欄に書く。そのあと、残りの手札、捨て札、見ていない位置、山札の未知の部分を前と同じに配る。
- 「一様」の意味: 割り当ては、どの隠れた札が引いたばかりの札か、を含む。札を区別した時、引いた札が宣言の型を持つ割り当ては、どれも同じ確率になる。引いた札を先に、型を持つ札から一様に選び、残りを一様な順で配ると、そうなる。引いた札の種類 A の確率は、`unknown` のうち型を持つ札に占める A の割合で、残りの手札は残りの札からの非復元の一様な取り出し（多変量超幾何）になる。
- 止まった決定に手がない配り方: 相手の決定は、本物の対局では合法手を持つ。反応の窓は手札に Reaction がある時だけ、Bureaucrat の戻す決定は手札に勝利点カードがある時だけ尋ねる。前のサンプリングは、その札を手札から外して配ることがあった。`obscheck 3000 5 60000 20261216 1000` の `sampled_worlds` は、手のない決定で `index out of bounds: the len is 0 but the index is 0` の panic を起こして止まった。一時の出力を足して調べると、最初の 12,034 組のうち3組が手のない決定に届いた（組 5212 が Moat の窓、5324 と 9077 が Bureaucrat の戻す決定）。今の `determinize` は、止まった決定に合法手がなければ配り直す。棄却なので、残る配り方はどれも同じ確率のままである。`auto_single` が有効な時に、返った決定が2つ以上の手を持っていたことは条件にしない（上の「止まった決定が相手に教えること」）。
- テスト:
  - `a_sample_at_the_other_player_s_library_decision_round_trips_and_steps`: P0 の Library の決定で止めた小さな対局で、P1 の観測から 2,000 回 determinize し、どれも観測が元と等しく、census と区画の不変条件を守り、同じ決定を持ち、引いた札が P0 の手札にある Action で、P0 のどの手でも進められることを確かめる。
  - `determinize_deals_the_drawn_card_and_the_hand_uniformly`: 同じ対局で、引いた札の種類、手札の隠れた札、山札の未知の部分の組ごとに、上の式で確率を出す。120,000 回の determinize で `library deals: 32 allowed, 32 seen over 120000 determinizations` を出した。どの組も期待値から標準偏差の 5 倍以内にあり、許されない組は1回も出なかった（`cargo test --locked --lib determinize_deals_the_drawn -- --nocapture` を1回）。
  - `a_sample_at_the_other_player_s_reaction_window_holds_a_reaction`: P0 の Militia に P1 の Moat の窓が開いた所で、P0 の観測から 40,000 回 determinize する。どれも P1 の手札に Moat があり、窓に手がある。P1 の知らない 10 枚のうち Moat が 2 枚、手札が 5 枚なので、2 枚とも手札にある割合の期待値は 56 / 196 である。`cargo test --locked --lib -- --nocapture a_sample_at_the_other_player_s_reaction` を1回実行し、`reaction window: 11516 of 40000 samples hold both Moats, expected 11428.6 sd 90.4` を出した。
  - `the_possessor_sees_the_card_library_drew`: P0 のターンを P1 が操る時、P1 の観測は引いた札を持ち、サンプルはそれを変えない。
  - `the_marks_of_the_forced_decision_rule_are_public_and_kept_by_a_sample`: `Turn::returned` と `Turn::return_first` の4通りの組で、両方の見る側の観測がそれを持ち、サンプルが保つ。片方だけ違う2つの状態は、観測が違う。
  - `a_sample_of_another_player_s_selection_in_progress_starts_it_again`: 選んでいる途中の札は、持ち主と、そのターンを操る見る側のサンプルにだけ残る。P0 の Militia に P1 が1枚選んだ所で P0 の観測から 200 回 determinize し、どれも P1 の選択は空で、観測が元と等しく、残りの選択を進めると P1 の手札は 3 枚になる。

### 止まった決定が相手に教えること（まとめて進める環境の単位へ）

観測は、止まった決定の種類（誰が、誰のために、どのカードの何番目の決定か）を両方に見せる（Q-0012 の仮定）。決定があること自体が、決める人の手札について何かを示すことがある。基本セットの 25 種の決定について、決める人でない見る側に分かることを書く。どれも各フレームの `allows` と `among`、集合の選択の `pick_legal`、実行のループの `Rules::auto_single` の扱い（`frame.rs`）から読んだもので、測っていない。ただし Action/1 と Bureaucrat/1 は、下の「サンプリング」のとおり、二つの世界の検査が実際に見つけた。どの決定も変えていない。

`auto_single` が無効なら、合法手が1つ以上ある決定はどれも返る。有効なら、合法手が2つ以上ある決定だけが返る（ターンの最初の決定には、前のターンが何も返さなかった時の例外 A1 がある）。`Turn::returned` と `Turn::return_first` は、どの決定が返ったかから決まるので、決定があることと同じことを示す。

| 決定 | 決定があることから分かること（無効の時） | 有効の時に加わること | 卓の相手に分かるか |
|---|---|---|---|
| Action/0 | なし（毎ターン尋ねる） | 手札に Action があり、Action が残っている | 使うまで分からない |
| Action/1（Attack への反応の窓） | 攻撃された人の手札に Reaction（Moat）がある | なし（Stop と Moat の2つ） | 公開しなければ分からない（p.13） |
| Treasure/0 | なし（Stop がいつもある） | 手札に財宝がある | 出せば分かる |
| Treasure/1（Silver を出した時の Merchant の窓） | なし（Merchant と Silver の使用は公開） | 返らない（手が1つ。A1 を除く） | 同じ |
| Buy/0、Artisan/0、Workshop/0、Mine/1、Remodel/1 | なし（Supply、コスト、廃棄した札は公開） | なし | 同じ |
| Artisan/1（手札から山札の上へ） | なし（手札の枚数は公開） | 手札に2種類以上ある | 分からない |
| Bandit/1、Vassal/1 | なし（選ぶ札は公開された札） | なし | 同じ |
| Bureaucrat/1（勝利点カードを戻す） | 攻撃された人の手札に勝利点カードがある（直後に1枚を公開するので卓でも分かる） | 手札の勝利点カードが2種類以上 | 2種類以上かは分からない |
| Cellar/0、Chapel/0（集合を1枚ずつ選ぶ） | 手札が空でない。尋ねた回数は選んだ枚数を示し、尋ねたことは、最後に選んだ種類以上の種類がまだ手札にあることを示す | 毎回、手が2つ以上ある | 捨てた枚数と一番上（Chapel は廃棄した札の全部）だけ |
| Militia/1、Poacher/0（決まった枚数を捨てる） | Cellar と同じく、尋ねた回数と各回の手の数が、手札の種類の分け方を示す | 同上 | 捨てた枚数と一番上だけ |
| Harbinger/0 | なし（Stop がある。捨て札の枚数は公開） | なし | 同じ |
| Library/2 | 引いたばかりの札が Action である | なし（Stop と札の2つ） | 脇に置いた時だけ分かる（p.13）。手札に入れたら分からない |
| Mine/0 | なし（Stop がある） | 手札に財宝がある | 廃棄すれば分かる |
| Moneylender/0 | なし（Stop がある） | 手札に Copper がある | 廃棄すれば分かる |
| Remodel/0 | なし（手札の枚数は公開） | 手札に2種類以上ある | 分からない |
| Sentry/0 | なし（見た位置は公開） | なし（手が3つ） | 同じ |
| Sentry/1（戻した2枚の順） | 2枚とも戻した（卓でも分かる） | 戻した2枚の種類が違う | 種類が同じかは分からない |
| Throne Room/0 | なし（Stop がある） | 手札に Action がある | 使うまで分からない |

まとめて進める環境の単位への申し送り: 卓の相手より多くを観測が示すのは、Action/1、Library/2、Bureaucrat/1、集合の選択の回数、`auto_single` が有効な時の多くの決定である。相手の決定点で観測を作らない、`auto_single` を無効にする、決める人でない見る側には決定の種類を伏せる、のどれかを選ぶ。サンプリングは、決定に合法手があること（下）だけを条件にし、`auto_single` が有効な時に返った決定が2つ以上の手を持っていたことは条件にしない。A1 で返った決定は手が1つでもよく、観測からはどちらか分からないからである。

### 二つの世界の検査

マージした木では、二つの世界の検査が基本セットの対局を最後まで進められなかった（上の節）。直したこと:

- (a) 相手の手が二つの世界で違う時（手札が違うので、Militia の相手が捨てる札、Bureaucrat の戻す札、Remodel の廃棄などで起きる）、各世界が自分の手を取る。両方の世界の合法手の組を全部試し、進めた後に見る側の読み（下）が等しくなる組から1つを選ぶ。等しくなる組がなければ組を乱数で選び、その組を `unmatched` と数える。見る側の合法手は、二つの世界で違えば見る側に分かるので、同じでなければ失敗にする。
- (b) 選ぶ手は、いつもその決定が出す手である。Action と財宝の決定の Stop は、合法手にある時だけ選ぶ（マージした木では、Merchant の窓に Stop を選んでいた）。テスト `the_other_player_s_choice_is_one_the_decision_offers`。
- (c) 見る側の読み（`obscheck.rs`）は、観測と見た印を読まない。区画を読む `visible` に加えて、各手を `State::step` と同じ実行のループで1フレームずつ進め（`step_seen`）、手順のフレームが動いた時に、その動詞と、前後の区画の枚数から、公開された札を読む。読む出来事は、公開して戻した札（Moat の公開、Bureaucrat が見せて山札に戻す札）、手札全部の公開（Bureaucrat）、山札から公開して廃棄するか捨てた札（Bandit）、表向きに脇に置いた札（Library）、表向きに捨てた札（Vassal、Sentry、Library の脇の札）、廃棄、獲得、捨て札の一番上に出た札、何枚かを一度に捨てた枚数、シャッフル、フェイズの決定への答え（使った札、財宝をまとめて出す、買った札、フェイズを終える）である。最後のものは、財宝をまとめて出す途中で Silver の窓が止まる時、まとめて出したことが場の札よりも先に見えるからである（Q-0014）。フレームごとの実行は、毎手 `State::step` の結果と比べ、違えば失敗にする。テスト `the_reading_of_the_steps_holds_each_public_event_of_the_base_set` は、各出来事を基本セットのカードで1つずつ起こして読む。
- 読みの比べ方: 同じ手の中で、どの動詞とプレイヤーについても同じ札を見せたなら、順が違っても同じ読みとする。Throne Room で2回使った Bandit が、同じ4枚を2枚ずつ逆の順で公開した組は、知ることが同じだからである（シード 20261216 の 60,000 組で、順まで比べると `two_worlds` の組 12661 で落ちた。一時の出力で調べた）。
- 忘れる組（`forgotten`）: 捨て札に向かう途中で見せた札（公開して捨てた札、捨て札の一番上、何枚かを一度に捨てた枚数）は、同じ手の中で同じプレイヤーのシャッフルが捨て札を山札に入れると、印が証明できなくなる（`zones.rs` の印は下限）。それだけが違って観測が等しい組は、失敗でなく `forgotten` と数える。ほかの違いで観測が等しければ、今までどおり失敗である。テスト `a_shuffle_forgets_only_what_went_to_the_discard_pile_before_it`。
- 相手の手札を共有する組（`hand_worlds`）: 二つの世界の相手の手札が違うと、相手が札を使う手は、両方の手札に同じ札がある時しか比べられない。`hand_worlds` は、対局を進めて相手が札を使える Action の決定で止め、見る側の観測を determinize した状態と、その相手の手札以外の隠れた札（捨て札の隠れた札、見る側の見ていない位置、山札の未知の部分）を配り直した状態を組にする。2つの観測が元と等しいことを確かめてから、同じ検査で進める。テスト `two_worlds_sharing_the_other_player_s_hand_observe_the_same_until_told_apart`。
- 失敗の報告: 観測が違うのに読みが等しい手は、決定の種類、直前の手、観測の違った所（スタックなら違った2つのフレーム）を挙げて落ちる。例: 下の植えた誤り 1 の出力。
- 検査の道具（PR 18 の第2回のレビューの提案 1 から 5）: 実行のループが呼ぶ確認（往復、サンプルの始めの観測、サンプルの対局、ログの再生、抜いたログの再生）を差し替えられるようにし、どれかが失敗するとその名前で数えられ、panic も数えられることを確かめた（`run_reports_each_check_that_fails`）。例の終了の判定を `Report::failed` にし、その各項と `TwoWorlds::clean` の各項を確かめた（`the_verdicts_read_each_term`）。古い二つの世界のテストは、二つの世界が違って始まり、見分けられた組があることを確かめる。サンプルは平均 40 手以上進めてから取ることを確かめる（`depth`）。公開の数は1つずつ名前で比べる（`each_public_counter_is_named_when_it_alone_differs`）。札の数の恒等式は、1枚多いか少ない札と、1つ多い隠れた場所で落ちる（`the_identity_check_fails_on_one_card_or_place_off`）。
- 限界: 読みが持つのは、基本セットのカードが使う公開の動詞と、`RevealInPlace`、`TopToHand`、`RevealDiscard`、公開して山札へ戻す `DiscardToDeck` である（後の4つは書いたが、基本セットのカードでは起きない）。組は最初の違いで止まる。自分の手を取る時の先読みは1手で、集合の選択の途中の手が後で合わなくなることがある（`unmatched`）。`hand_worlds` は相手の手札の漏れを試さない（手札が同じなので）。相手のカードごとの使用は、エージェントが買う札に左右される。

### 確かめたこと（統合の単位）

数はどれも1回の実行の出力で、コマンドを添える。release の例は、HEAD adf258d でビルドした写しを動かした（その後のコミット 744ac85 は、テストの表示1行とコメントだけを変えた）。共有のマシンなので、時間は暫定である。

- 検査、書式、テスト（HEAD 744ac85）: `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は終了コード 0。`cargo test --locked` は `test result: ok. 269 passed; 0 failed` と文書テストの `test result: ok. 2 passed; 0 failed` を出した（マージした木の f00ec26 では `test result: FAILED. 251 passed; 2 failed` の 253）。`./check_mutations.sh` は `mutations: 28 of 28 rejected for the stated reason` と `unit tests: 269 passed` を出した。
- 観測の検査（release）: `./obscheck 3000 5 60000 20261216 1000` は終了コード 0 で、`obscheck agent=Uniform games=3000 capped=0 steps=1547110 round_trips=3100220 at_own_decision=1547110 failures=0 panics=0`、`obscheck agent=Greedy games=3000 capped=0 steps=1168302 round_trips=2342604 at_own_decision=1168302 failures=0 panics=0`、サンプルの対局 `playouts from determinized states=15000 steps=6806362 capped=0` と `=14972 steps=7122567 capped=0`、両方で `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000` を出した。二つの世界は次のとおりで、`equal` は `compared` と等しく、`observations_differ` と `forgotten` の和は `told_apart` と等しい。
  - `two_worlds pairs=60000 differ_at_start=38391 depth=0 compared=7885707 equal=7885707 told_apart=58765 observations_differ=53585 forgotten=5180 counters_differ=0 finished=1235 own_choices=872632 unmatched=10757`
  - `sampled_worlds pairs=59932 differ_at_start=53294 depth=4773002 compared=5615825 equal=5615825 told_apart=58472 observations_differ=52296 forgotten=6176 counters_differ=0 finished=1460 own_choices=764563 unmatched=9943`
  - `hand_worlds pairs=59904 differ_at_start=27499 depth=5923681 compared=5123431 equal=5123431 told_apart=58378 observations_differ=52987 forgotten=5391 counters_differ=0 finished=1526 own_choices=700162 unmatched=9776`
  - シード 777001（同じコマンド、終了コード 0）: 往復は Uniform `steps=1546976 round_trips=3099952 ... failures=0 panics=0`、Greedy `steps=1176534 round_trips=2359068 ... failures=0 panics=0`、再生は両方で `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000`。`two_worlds pairs=60000 ... compared=7833057 equal=7833057 told_apart=58734 observations_differ=53594 forgotten=5140 counters_differ=0 ... unmatched=10750`、`sampled_worlds pairs=59935 ... compared=5671490 equal=5671490 told_apart=58456 observations_differ=52383 forgotten=6073 counters_differ=0 ... unmatched=9896`、`hand_worlds pairs=59903 ... compared=5119379 equal=5119379 told_apart=58384 observations_differ=53043 forgotten=5341 counters_differ=0 ... unmatched=9784`。
- カードごとの使用: 例の `plays_viewer/other` の行は、比べた手のうち、その札を使った手の数を、見る側と相手に分けて出す。シード 20261216 の3つの検査の和は、Gardens を除く 25 種のどれも両方で 500 を超え、最小は見る側で Bandit の 5,753、相手で Artisan の 681 だった（未追跡のスクリプトで、3つの `plays_viewer/other` の行を足した）。Gardens は使う札でないので 0 である。検査ごとでは、`two_worlds` と `sampled_worlds` の相手の使用は、5 コスト以上の札（Artisan、Bandit、Council Room、Festival、Laboratory、Library、Market、Mine、Sentry、Witch）で 500 に届かない（`two_worlds` の Artisan は 24）。相手の手札が二つの世界で違うと、相手の使用は両方の手札に同じ札がある時しか比べられないからで、`hand_worlds` を足した理由である。`hand_worlds` だけでも、Artisan の相手の 460 のほかは 500 を超えた。シード 777001 の和も、最小は相手の Artisan の 704 だった。
- シードの対局は変わらない: `./selfcheck 100000 2000 20261216 1000` と `./selfcheck 50000 1000 4242 1000` の出力から時間の行を除いた行は、マージの作業者の出力（f00ec26）と `diff` で同じだった。`selfcheck agent=Uniform games=100000 steps=51550664 decisions=39629238 turns=11871586 capped=0 panics=0 census_failures=0 invariant_failures=0` と `selfcheck agent=Greedy games=100000 steps=38855106 decisions=27427153 turns=7169144 capped=0 panics=0 census_failures=0 invariant_failures=0`、シード 4242 は `steps=25832183 decisions=19867152 turns=5945654`（Uniform）と `steps=19470396 decisions=13737452 turns=3587145`（Greedy）。
- `caller` は `record and replay: 1172 events, equal final state, turns=123` で終わった。大きさ（`cargo test --locked --lib -- --nocapture print_sizes`）は `State 5734`、`Observation 5866` で、マージした木と同じだった（`unreached` の1バイトは詰め物に入った）。速さ（暫定）: `./speed 10000 10000000 1000000` を1回実行し、`ns_per_observation=289.4`、`ns_per_determinization=415.2` を出した。直前と直後の 1 分の load average は 5.09 と 5.60（`sysctl -n vm.loadavg`）。determinize は、フレームの宣言をたどり、止まった決定の合法手を1回求める分が増えた。マージの作業者の `261.1` とは負荷が違うので比べない。
- 植えた誤り: 1つずつ HEAD adf258d の写しに植え、`cargo test --locked --lib` と `cargo run --release --locked --example obscheck -- 200 2 3000 20261216 1000` を1回ずつ実行して戻した（未追跡のスクリプト。終わった後の `git status --short -- engine` は空）。
  1. Library の札を見せる（`drawn` を `cards` に）: テスト3つ（`the_card_library_drew_is_hidden_from_the_other_player`、`a_sample_at_the_other_player_s_library_decision_round_trips_and_steps`、`determinize_deals_the_drawn_card_and_the_hand_uniformly`）が落ち、例は終了コード 1。`two_worlds` は `first_failure pair 1726: the observations differ where the viewer reads no difference, at Library/2 after Action/0 Card(CardId(15)), in the frame stack at 2: Some(Card(Library(Skip(Skip { owner: Player(1), card: Slot(7) })))) against Some(Card(Library(Skip(Skip { owner: Player(1), card: Slot(9) }))))` を出し、`sampled_worlds` も同じ形で落ちた。
  2. 表のほかの隠す欄（届かない欄の4つの群: 運ぶ結果、捨てる時の窓、選んだ源、計画した手順の札）を1つずつ見せる: どれも `a_frame_field_declared_unreached_is_counted_and_fails_the_round_trip` が落ち、例は終了コード 0 だった。対局はこれらの欄を決定の下に置かないので、例では起きない。
  3. 隠した欄を本物の札で埋める（観測が隠す前の札をスレッドの値に残し、determinize がそれを配る）: `determinize_deals_the_drawn_card_and_the_hand_uniformly` だけが落ちた。往復と二つの世界の検査は通った（例は終了コード 0）。観測からは漏れないが、サンプルが一様でなくなる誤りで、一様さのテストだけが捕まえる。
  4. 読みから手札全部の公開を外す（Bureaucrat）: テスト4つ（読みのテストと3つの二つの世界のテスト）が落ち、例は終了コード 1。`two_worlds` は `first_failure pair 88: the observations differ where the viewer reads no difference, at Action/0 after Action/0 Card(CardId(2)), in unknown` を出した（`CardId(2)` は Bureaucrat。検査が厳しすぎる側で落ち、出来事を読んでいることを示す）。
  5. 公開された手札の札を観測から外す（相手の手札の札と印を観測に残さない）: テスト8つ（`the_cards_the_marks_prove_in_the_other_player_s_hand_and_discard_pile`、`the_observation_changes_when_the_viewer_learns_something`、3つの二つの世界のテストなど）が落ち、例は終了コード 1。3つの二つの世界の検査がどれも `the viewer can tell, the observations agree, at Action/0 after Action/0 Card(CardId(2))` で落ちた（見る側が Bureaucrat で相手の手札を見た所。隠しすぎる側で落ちる）。手札の札だけを外し印を残した最初の植え方は、印が観測を違えるので二つの世界では捕まらず、往復（`P1 determinized: P0 hand marks Slot(0) past the hand`）とテスト7つが捕まえた。
  6. 相手の選んでいる途中の札を見せる: テスト5つ（`the_other_player_s_selection_is_hidden_unless_the_viewer_controls_the_turn`、`a_sample_of_another_player_s_selection_in_progress_starts_it_again`、3つの二つの世界のテスト）が落ち、例は終了コード 1。`two_worlds` は `first_failure pair 5: the observations differ where the viewer reads no difference, at Militia/1 after Militia/1 Card(CardId(5)), in P0 selection` を出した。
  7. `Turn::returned` を観測で隠す: テスト2つ（`the_marks_of_the_forced_decision_rule_are_public_and_kept_by_a_sample`、`the_turn_its_counters_tokens_and_the_extra_turns_queued`）が落ちた。例は終了コード 0 だった。二つの世界で同じ値になる印なので、検査の対局では違いが出ない。

## PR 17 の3回目のレビューの前に直したこと（整理の単位）

PR 17 の第2回のレビュー（HEAD bbac226）の提案と、統合の単位が残した2つ（`state.rs` の説明と `check_mutations.sh` の拒否）を閉じた。エンジンの振る舞いは変えていない。変えたのはテスト、コメント、検査の台本、文書で、HEAD dbc20fe からの差は、この節のコミットのほかに 4 つのコミットである。数は、書き添えたコマンドの1回の実行の出力である。測ったコミットは 627db6f（この節と PR の本文だけが後に足された）。

- 最も深い連鎖のテスト: 前は、詰め物の先頭の Market が、どの連鎖の王国にもあり、自分の行（`plan` 4）だけで 7 段に届き、`7 + 20 = 27` が Attack と Moat の行によらず成り立っていた。Market をほかの詰め物の前から外し（Village、Festival、Laboratory、Smithy、Cellar、Chapel、Workshop。Sentry と Poacher は詰め物にもともと入っていない。葉になるときだけ王国に入る）、Attack と Reaction の行が上限を決めるようにした。`cd engine && cargo test --locked --lib the_deepest_chain -- --nocapture` は、Bandit、Bureaucrat、Militia、Witch で `stack 27/27`、ほかの葉で `24/27` から `26/27`（Market の葉が 26）、固定される記録はどれも `21/61` と表示した。
  - 植えた誤り（`engine/src/setup.rs` の `RUNS` の行を1つずつ書き換え、`cargo test --locked --lib` を1回ずつ走らせ、`git checkout -- src/setup.rs` で戻した）:
    - D1、Moat の `fires` を 2 から 1 に: `the_deepest_chain_reaches_the_stack_bound` が、測った `stack` が導いた上限を超えて（`Bandit: Measure { stack: 27, ... }`、`setup.rs:690` の `m.stack <= stack`）落ち、`the_stack_bound_follows_the_deepest_kind` も落ちた（`267 passed; 2 failed`）。前の詰め物では、このテストは通った（第2回のレビューの D1）。
    - D4、Vassal の `plan` を 3 から 2 に、D6、Witch の `plan` を 2 から 1 に: 連鎖のテストは通り、`each_hook_writes_the_frames_setup_counts` が落ちた（`268 passed; 1 failed`）。D5、Bandit の `cont` を 4 から 3 に: 連鎖のテストは通り、`the_stack_bound_follows_the_deepest_kind` が落ちた（`268 passed; 1 failed`）。
    - D2、Militia の `cont` を 1 から 0 に、D3、Throne Room の `cont` を 1 から 0 に: どちらも 273 のテスト全部が通った（`273 passed; 0 failed`）。Moat のある王国では、この行の項（`opens` は Militia が 5、Throne Room が 4）が `cont` より大きいので、上限を決めない（`stack_bound_of` の式で読んだ。推論）。第2回のレビューも、捕まえるテストはないと書いた。
  - D4 から D6 を連鎖のテストが捕まえない理由は、`stack_bound_of` の式で読んだ（推論）。連鎖の王国には Moat があり、Attack の `opens`（2 + Attack の 1 + `fires` の 2 = 5）が、Witch の `plan`（`running` は 3）と Bandit の `cont`（4）より大きく、Vassal は自分の項が 6 で、深い方の Attack の 7 より小さいので、その行は上限を決めない。それらを決める王国で上限を確かめるのは、上の2つのテストである。連鎖のテストを弱めて通した植えはない。
- 集合の選択の説明と、最小が最大を超える仕様（`frame.rs` の `pick_legal` の説明、G3 の項）: 説明の実効の最小を、`min` と `max` と源の認められた札の数の一番小さいものに直した。振る舞いは変えていない。`min` が `max` を超える仕様はどのカードにもなく、そのとき集合は `max` で閉じる（`need` は `min` を読むので、Stop は出ない）。
  - 道具: テスト専用の `Selects`（`set_picks` の `Spec`、`take` が受け取った枚数を記録する）を、`pick_legal` と `apply_pick` だけでなく、本物の `pick_answer` から動かす（`answer_walk`）。閉じるたびに、`take` がちょうど1回、印のついた枚数で呼ばれたこと、測るときの `short_sets` を確かめる。
  - `a_minimum_above_the_maximum_closes_the_set_at_the_maximum`（`min` 3、`max` 2、Copper、Estate、Smithy 2 枚）: 届く集合は3つで、Smithy 2 枚には届かず、Stop は一度も出ず、3つの選び方はどれも最小に届かずに閉じたと数えられる。
  - `a_set_closed_short_of_a_minimum_of_two_is_counted_by_the_pick`（`min` 2、`max` 1）: 測る `Steps` は 1、測らない `Steps` は数えない。実効の最小を 0 にする植え（N10、`card.rs` の `pick_answer` の `(spec.min as u16).min(admitted)` に `* 0`）で落ちる。
  - `exhaustive_small_sources_reach_the_enumerated_sets`: 3 種類（Copper、Estate、Smithy）、4 枚までの源すべて（35 通り）を手札と捨て札に置き、`min` と `max` を 0 から 4、`allows` を 8 通りの部分集合にして、14,000 の場合を、`pick_legal` と `apply_pick` を通る道と `pick_answer` を通る道の両方で動かし、素朴な列挙と比べる。`min` が `max` 以下なら、届く集合は、大きさが実効の最小から `max` までの認められた札の集合に等しく、どれにも1つの選び方で届き、最小に届かずに閉じるものはない。`min` が `max` を超えるなら、届くのは `max` 枚で、どの選びも `need` 枚を残す集合（列挙は別の関数で書いた）で、閉じ方はすべて最小に届かないと数える。`cargo test --locked --lib set_picks -- --nocapture` は `exhaustive set picks: sources=70 cases=14000 min_above_max=5600 sets=20506 decisions=18960` と表示した（源は 35 通りを手札と捨て札で 70、`min_above_max` は `min` が `max` を超えた場合の数）。
  - `no_admitted_card_leaves_only_stop`: 最小が 1 以上で源に認められた札がない（`allows` が何も認めない時と、源が空の時）と、合法手は `[Stop]` で、Stop は集合を 0 枚で、最小に届かないと数えずに閉じ、札を選ぶ手は拒まれる。前は空で、集合は黙って閉じた。決定が呼び出し側に戻りうる（`auto_single` を無効にした時と、最初の決定を手が1つでも返す規則の時）。基本セットのカードはここに届かない。第2回のレビューが読んだとおり、Militia は手札が3枚を超える時だけ、Poacher の `min` は手札の枚数で抑えられる。
  - 植えた誤り（`engine/src/frame.rs` と `engine/src/card.rs` に1つずつ書き、`cargo test --locked --lib set_picks` を1回ずつ走らせ、`git checkout --` で戻した。テストは 0.23 秒以内に終わった）:
    - N10（`pick_answer` の最小を 0 に）: 3つ、`a_set_closed_short_of_a_minimum_of_two_is_counted_by_the_pick`、`a_minimum_above_the_maximum_closes_the_set_at_the_maximum`、`exhaustive_small_sources_reach_the_enumerated_sets` が落ちた。第2回のレビューでは、どのテストも落ちなかった。
    - `closed_set` の最小が `min` 固定（認められた札の数で抑えない）: `no_admitted_card_leaves_only_stop` と、全数のテストが落ちた。
    - `need` を `max` でも抑える（`pick_legal` の振る舞いを変える）: `a_minimum_above_the_maximum_closes_the_set_at_the_maximum` と全数のテストが落ちた。`[Stop]` を空に戻す（`need > 0` の時だけ Stop）: `no_admitted_card_leaves_only_stop`、性質のテスト、全数のテストが落ちた。
    - 第2回のレビューの N01 から N09（床を最初の種類にする、`allows` を無視する、最後の種類を繰り返せない、Stop が1つ遅い、`max` でも種類を出す、1枚足りない種類を出す、残りを減らさない、最小を `max` から読む、`closed_set` の比較が1つずれる）は、`set_picks` の5つのテストのうち3つか4つが落ちた（N03 と N05 が4つ、ほかが3つ）。13の植え（N01 から N10 と、上の3つ）のどれも、2つ以上のテストが落ちた。
- `state.rs` の `stack` の説明: 古い前提（相手の決定にあるフレームは隠れた札を持たない、F6）を、今成り立つこと（フレームは持つ札を `frame::Holds` で宣言し、観測が隠す）に書き換えた。コメントだけの変更である。
- `check_mutations.sh`: 統合の単位が手で確かめた5つの拒否を足した。`cd engine && ./check_mutations.sh` は `mutations: 33 of 33 rejected for the stated reason` と `unit tests: 273 passed` を出した。それぞれが出したエラーは次のとおりである（台本の `expect` が、この行を含むかを確かめる）。
  - Library の `holds!` の行を外す: ``error[E0277]: the trait bound `library::Skip: Holds` is not satisfied``
  - `Skip` に宣言のない欄を足す: ``error: pattern requires `..` due to inaccessible fields``
  - Library の引いた札を型で公開にする（`holds!(Skip { owner, card })`）: ``error[E0277]: the trait bound `ids::Slot: Public` is not satisfied``
  - Mine の `cap` を型で公開にする（`holds!(GainTreasure { owner, cap })`）: ``error[E0277]: the trait bound `ids::Cost: Public` is not satisfied``
  - `EngineFrame` の `Holds` の `Pay` の腕を外す: ``error[E0004]: non-exhaustive patterns: `&mut EngineFrame::Pay(_)` not covered``
  - 時間（暫定。共有のマシンで、`sysctl -n vm.loadavg` は `{ 4.40 5.57 6.00 }`）: 前の台本（`git show dbc20fe:engine/check_mutations.sh`）の `--no-unit-tests` は 49.971 秒、足した後の同じ実行は 58.995 秒で、5つ分で約 9 秒増えた（`time` の total）。単体テストを含む足した後の全体は `real 1m33.394s`。
- 数: `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は終了コード 0。`cargo test --locked` は `test result: ok. 273 passed; 0 failed`（前の 269 に、足した4つのテスト。文書テストは `2 passed`）。`State` の大きさは `cargo test --locked --lib -- --nocapture print_sizes` が `State 5734`、`Observation 5866` と表示し、`turn.rs` の `todo!(...)` の本体は `grep -c 'todo!' src/turn.rs` が 14 と表示した。
- 対局は変わらない: release でビルドした例を、`cd engine && ./target/release/examples/selfcheck 100000 2000 20261216 1000` と `selfcheck 50000 1000 4242 1000`、`./target/release/examples/obscheck 3000 5 60000 20261216 1000` で動かした。`selfcheck agent=Uniform games=100000 steps=51550664 decisions=39629238 turns=11871586 capped=0 panics=0 census_failures=0 invariant_failures=0` と Greedy の `steps=38855106 decisions=27427153 turns=7169144`、シード 4242 の `steps=25832183 decisions=19867152 turns=5945654`（Uniform）と `steps=19470396 decisions=13737452 turns=3587145`（Greedy）は、統合の単位の出力と同じ数だった（時間の行を除く）。`obscheck` は終了コード 0 で、`steps=1547110 round_trips=3100220` と `steps=1168302 round_trips=2342604`、`two_worlds ... compared=7885707 equal=7885707`、`sampled_worlds ... compared=5615825 equal=5615825`、`hand_worlds ... compared=5123431 equal=5123431` も同じだった。

## M1 が動かす仕組みの通し

grounding の表の行ごとに、どの型で表すかを書く。どれも設計の意図で、動かしていない。

- Throne Room と Caravan: `ActionPhase` が Throne Room を選ばせる。`Choose`（`Option<Slot>`）で Caravan を選ぶと `Step::Play { times: 2, by: Throne Room }`。Caravan が場に入り、Throne Room が Caravan の `keeps` に入る。1回目の使用で `at_next_turn` が保留効果を登録し、2回目は同じ値なので同じ項目の数が 2 になる。Clean-up で、保留効果のホストの Caravan と、その `keeps` の Throne Room が残る。
- Outpost: 使うと、`turn_has(Flag::OutpostPlayed)` と `previous_turn_was_mine` を読み、印を立てる。条件を満たせば `cleanup_draw(3)`、`extra_turn(Outpost)`、`hold_until_next_turn(me)` を書く。最後のものは場に残すだけの項目で、窓には出ず、次のターンの始めに消える（Seaside2nd の PDF 5 ページ目）。
- Possession: `extra_turn(Possessed)`。そのターンに得た追加ターンは、ターンが終わった時に列の最後に入る。Outpost のターンが先、Possession のターンが後である（Dominion-Alchemy-Rules の PDF 5 ページ目）。そのターン、`State::actor` が所有者を返し、獲得は手順の中で所有者の捨て札に行き、廃棄は `PossessedTrash` に置かれ、Clean-up の後に戻る。Potion は `Cost::potion` と `Turn::potions`。
- Ratcatcher と Royal Carriage: 使うと `to_tavern` で酒場マットへ。`TRIGGERS` が `Live::Tavern` で働く。窓で選ぶと、エンジンの `Step::Call` が場に出し、呼んだ札の `Me` を `Fired::me` に入れて `fire` を呼ぶ。Ratcatcher はターンの始めの窓で手札を1枚廃棄し、Royal Carriage は `When::ActionResolved` の窓（使ったカードが場に残っている時だけ）で、`Fired::play` を的に `Plan::replay(target, me)` を書く。酒場の札は窓で使用済みにしないので、2枚目も同じ窓で呼べる。
- Inheritance: 購入の答え `BuyAnswer::Event`。`Behavior::ONCE_PER_GAME` なので、`Tokens::events_used` の印が立った後は購入の候補に出ない。Supply の勝利点でない Action（4 コイン以下）を選び、`Step::Inherit` が長く脇に置く記録にして `Tokens::inherited` に種類を入れる。`types_of(Estate, Whose::Player(p))` がその種別を、`behavior_of(Estate, Whose::Player(p))` がそのフックを返し、使う時、窓の候補、Duration の判定はこちらを読む（Dominion-Adventures-Rules の PDF 17 ページ目）。
- Druid: 準備で Boon の山から3つを `FateDecks::druid` に表向きに置く。答えの型は `Boon`（`BOONS` の番号）で、`Choice::Card` にその Boon のカード番号を出す。`receive_druid_boon` が受け取り、Boon は Druid の脇に残る。
- Werewolf: `phase()` が Night なら `hex_others(me)`。Hex を1枚だけめくり、この使用で守られていない各相手がそれに従う（Dominion-Nocturne-Rules の PDF 3 ページ目）。Night でなければ3枚引く。どちらでも Attack なので Moat の窓が開く。
- Hex から来る State と Turn の印: `take_state` が `Tokens::states` に印を立て、同じカードの裏の面を外す。Buy フェイズの始め（`When::BuyPhaseStart`、Action フェイズの終わりで最初の財宝の前）に、State のカード `Envious / Deluded` のトリガー（`Live::Held`）が `return_state` で返し、`Flag::NoActionBuys` か `Flag::EnviousTreasure` を立てる。購入の候補と、Silver と Gold が読む `turn_has` に効く（Dominion-Nocturne-Rules の PDF 10 ページ目）。Miserable と Twice Miserable は `SCORE` で終わりに引かれる。
- Pooka と Cursed Gold: Pooka の `COMPANIONS` が Heirloom の Cursed Gold を名指しし、準備が初期の Copper を1枚置き換える。Cursed Gold は `Autoplay::Unsafe` で、まとめて出すモードでは出ない。
- Way of the Mouse: 準備で Mouse の札を長く脇に置く記録にする。`ChooseWay` で Mouse を選ぶと、Way の `WAY` フックが `play_aside` を書き、その札の `PLAY` を `This::Aside` でたどる（Dominion-Menagerie-Rules の PDF 14 ページ目）。
- Trait（Cheap、Reckless）: 各カードの `TraitRule`。Cheap は `cost_of` で 1 下げ、Reckless は `Playing { follow: 2 }` と、場から捨てる時の山への返却。
- Band of Misfits と Overlord: F1 のとおり。Overlord を Throne Room で2回使う時、2回目は1回目に選んだ札（`acts_as`）の指示をたどる（Dominion-Empires-Rules の PDF 10 ページ目）。Debt は `Cost::debt` と `Tokens::debt`、返済は購入の答え `BuyAnswer::PayDebt`。
- Tomb: ランドスケープの `TRIGGERS`（`When::Trash`、`Live::Table`）。`add_vp` は Possession のターンなら所有者に行く。
- Merchant: `this_turn(owner, When::Played, FirstSilver)`。`wants` が、`Fired::play` が持ち主（`Fired::player`）の Silver で、このターン初めての Silver（`played_this_turn == 1`）の時だけ働く。2枚の Merchant は同じ値なので、数 2 の1項目になる。
- Moat、Militia、Bureaucrat、Bandit、Witch: Attack を使うと、効果の前に各相手の `Window(AttackPlayed)` を開く。Moat は `Fired::attack` を `unaffected` に渡して印を付け、`EachOther` が飛ばす。Militia は集合を選ばせ、Bureaucrat は `reveal_topdeck` で見せながら山札の上へ（手札に勝利点が無ければ手札全部を公開）、Bandit は上の2枚を表向きの脇の群に出して選ばせ、残りを捨てる。Witch は Curse の獲得。
- Sentry、Library、Harbinger、Vassal、Artisan: Sentry は上の2枚を見て、位置ごとに廃棄、捨てる、戻すを選び、2枚とも戻して種類が違えば順を選ぶ（`place_known`）。見た札のない位置は尋ねない。Library は `draw(..).after(..)` で1枚ずつ引き、Action なら脇に置くかを尋ねる。Harbinger は捨て札から山札の上へ。Vassal は山札の上を表向きに捨て、`after` で受け取り、Action なら使うかを尋ねる。Artisan は手札への獲得と、手札から山札の上への移動。
- Cellar、Chapel、Poacher、Council Room、Gardens: Cellar は集合を捨ててその枚数を引く。Chapel は 4 枚までの集合を廃棄する。Poacher の集合の大きさは、選ぶ時点の空の Supply の山の数（`empty_supply_piles`）と手札の少ない方。Council Room は相手にも1枚引かせる。Gardens は `owned`（手札、山札、捨て札、場、マット、脇の札）を 10 で割る。

## 審査の9つの負荷ケース

どれも型の上で追ったもので、動かしていない。

1. Throne Room が Throne Room を使い、それが Caravan と Village を使う: TR2 は Caravan と Village の `keeps` に、TR1 は TR2 の `keeps` に入る。Caravan は保留効果のホストなので残り、TR2 と TR1 も残る。Village は残らない。保留効果は同じ値なので1項目で数が 2、ホストはどちらも Caravan。
2. Possession のターンに Militia、所有者の Moat、Band of Misfits、獲得: 決定は所有者が答える。Militia の窓は所有者のもので、所有者が自分の Moat を出す（Dominion-Alchemy-Rules の PDF 5 ページ目）。Band of Misfits は `Whose::Nobody` で Supply を見る。獲得は所有者の捨て札へ行き先ごと変わる（F7）。勝利点トークンも所有者に行く。
3. Sentry で1枚廃棄、1枚戻した後、5枚引く途中でシャッフル: 戻した札は本人だけが知る山札の位置。引く手順は1枚ずつ取り、山札が空になった所でシャッフルの窓を通る。捨て札の見た印は消える。相手は廃棄された札だけを知る。山札の札を捨て札へ送ってからシャッフルする操作は、1枚ずつにすると結果が変わるので、そうした動詞は一括の手順にする。
4. Library で Action を脇に置きながら山札が尽きる: 脇の札は表向きの群（数）にあり、シャッフルに入らない（Dominion2nd の PDF 13 ページ目）。引いた札は `after` の続きが受け取る。最後に `discard_aside` が群を捨てる。
5. ターンの始めに Caravan、酒場の Ratcatcher、Reckless か Cheap の山: 窓の候補は Caravan（保留効果）と Ratcatcher（酒場の札）の2つで、本人が順を選ぶ。必須の Caravan が残る間は Stop を出さない。Reckless と Cheap はターンの始めの効果ではない。後の拡張のランドスケープや State の始めの効果も `Source` で同じ窓に並ぶ。
6. Night の Werewolf と、山札を公開させる Hex、State を与える Hex: Hex は1枚だけめくり、各相手が従う（`hex_others`）。12 枚の Hex はこの回でカードのファイルにした。War は `reveal_top(..).after(..)` を繰り返し、Famine は `reveal_top`、`discard_aside_of(Action)`、`shuffle_aside_into_deck`、Bad Omens は `deck_to_discard` の後に `discard_to_deck_shown` と `reveal_discard`、Haunting は `topdeck`、Delusion と Envy と Misery は `take_state`。Deluded と Envious は Buy フェイズの始めの窓で返され、印になる。
7. Inheritance の Estate を Throne Room で使う、Band of Misfits の対象に Estate: Throne Room の `allows` は `Whose::Player` で Estate を Action と見る。Band of Misfits は `Whose::Nobody` なので Estate の山を選べない（G6）。Inheritance 自体も書けるようになった。
8. 後のマイルストーン: 下の「後のマイルストーンの仕組み」。
9. AI の側: サンプリングは観測を1回コピーし、相手の見えない位置に `unknown` の数から配る。状態に未来がないので、ノードごとに新しい `Chance` で進められる。観測とサンプリングはどの決定点でも定義する。相手の決定点では、フレームの宣言どおりに札を隠し、止まった決定に手がある配り方だけを引く（統合の単位）。観測の単位でも統合の単位でも、どの決定点でも両方の見る側について往復を確かめた。費用は暫定で測った（「観測、サンプリング、ログ（観測の単位）」）。

## 容量の表（F4、B4）

どの行も上限での扱いを決めたが、動かしていない。「準備で拒否」は、`Kingdom::start` か `from_names` が `SetupError` を返すという意味で、式は決めたが動かしていない。「カーネルの単位」は、式も決めていない行である。

| 容量 | 値 | 上限での扱い |
|---|---:|---|
| 区画に入る種類 `MAX_KINDS` | 63 | 準備で拒否。Boon、Hex、State、ランドスケープは数えない。山札の位置は種類を 6 ビットで持ち、種類 63 を両方が見た値を不明の印にしたので、63 まで。`Slot::new` が 63 以上を拒むので、63 以上の `Slot` はなく、その位置も作れない（テスト `a_cell_cannot_be_built_for_a_slot_at_or_above_the_kind_limit`）。テスト `deck_cell_never_reads_as_unknown` が、全部の種類と「見た」の値で、分かった位置が不明の印にならないことを確かめる。 |
| 1種類の枚数 | 255 | ルールから。2人戦で最も多い Copper でも 60 枚。`Zones::new` が 255 を超える種類を拒み、移動は枚数を保つので、どの区画も超えない（テスト `zones_new_refuses_more_cards_than_a_deck_holds_or_255_of_one_kind`）。 |
| 王国の山 `Kingdom::piles` | 11 | 準備で拒否。王国 10 と bane 1。 |
| ランドスケープ | 6 | 準備で拒否。 |
| Trait `Kingdom::traits`、`Landscapes::traits` | 2 | 準備で拒否。 |
| Supply の山 | 24 | 準備で拒否。 |
| 分割の山の種類 `PileOrder::Runs` | 4 | 準備で拒否。M1 にはない。Castles の 8 は後の作業。 |
| 1つの決定の手 `Legal::MAX` | 128 | ルールから。63 種類 + ランドスケープ 6 + モード 8 + Stop = 78。全カードから名前を選ぶ決定は M1 になく、後の作業。 |
| フレームの積み `STACK_CAP` | 96 | `Steps::flush` が積む前に実行時に確かめ、超えればこの行を名指しして止まる。準備の `stack_bound` は、ループが積むフレームから種類ごとに導く（`setup.rs` の `stack_bound_of`）: 使用の下の 2（財宝なら 3）、使用が開く窓と `Playing`、窓が源を解決する時の窓自身と源のフレーム（王国の種類の `fires` の最大）、フックと続きのフレーム（`RUNS` の `plan` と `cont`）。別の札を使う種類（`Impl::plays_cards`）の札1枚ごとに1段を足す。Throne Room と Vassal は、自分が始めた使用の下に `Resolved` しか残さないからである。基本セットで最も深い王国は 7 + 20 = 27 で、`STACK_CAP` の 96 より小さい（テスト `no_kingdom_of_the_base_set_is_refused_for_a_bound`）。測った値は「基本セットの単位で確かめたこと」にある。 |
| 窓の使用済み | 64 + 8 ビット | 溢れない。手札と場の札は `Slot` ごと、ランドスケープは番号ごと。酒場の札と保留効果は印を使わない（マットの枚数と項目の数で消える）。 |
| 1つのフレーム | 16 バイト | コンパイル時の確認。実測 14 バイト。 |
| 1つのフックの手順 `Steps` | 上限なし | 32 個まで状態の外の固定の場所に、それを超えるとヒープに移る（`STEPS_INLINE`）。複製されない。テスト `plan_runs_in_written_order` が 35 個で順を確かめる。本当の上限は上のフレームの積み。 |
| 保留効果 `PENDING_CAP` | 24 | 同じ値（プレイヤー、タイミング、寿命、フレーム）は1項目にまとめ、数を数える（`u16`）。`later` のフレームは大きさ 0 とコンパイル時に確かめる。準備の `pending_bound` は、王国の種類の `later` の変種の数（`frames!` が数える `Impl::later_frames`）にプレイヤーの数を掛ける。基本セットで `later` を持つのは Merchant だけで、Merchant のある王国では 2、ない王国では 0。Boon、ランドスケープ、State、場に残すだけの項目は、それを受け入れる単位が足す。 |
| 場に残す理由 `Played::keeps` | 64 ビット | 溢れない。場の記録の集合なので、場の記録 64 と同じだけ持てる。何枚の Royal Carriage が同じ札を使い直しても入る。 |
| 予約された追加ターン `ExtraTurns::queue` | 4 項目 | 下の「追加ターンの列」。満杯なら、同じプレイヤーと種類の最後の項目に数を足す（順だけが変わる）。それもなければ `dropped` に数え、そのターンは取らない。panic しない。 |
| 山札の位置 `DECK_CAP` | 320 | 準備で、対局の総枚数がこれを超えたら拒否（`Zones::new` が `None` を返す）。1人の山札は総枚数を超えない。上限の山札に札を入れる移動は何もしない（テスト `a_full_deck_refuses_every_move_into_it`）。準備が受け入れる王国の総枚数は最大 270 と測った（基本の山 150、初期の山札 20、王国の山 100。基本セットの単位の自己検査の `cards_in_game=270`）。M1 の全部のカードの最大は数えていない（A の提案 5 の手計算では、Colony、Platinum、Potion、bane、Will-o'-Wisp を全部入れると 320 に近いか超える）。それらを受け入れる単位が数える。 |
| 場の記録 `IN_PLAY_CAP` | 64 | 準備の `pinned_bound` は、決定からの使用の 1 に、別の札を使う種類の札1枚ごとに 3 を足す。その札は1ターンに2回まで使われ（手札か捨て札から1回、または Throne Room から2回）、1回の使用で1枚を使う。Throne Room は使った札を Clean-up まで固定し、Vassal は自分と使った札を解決の間だけ固定するので、1枚ごとに自分と2枚で 3 である。Throne Room と Vassal が両方ある王国で 61 で、64 より小さい。B は、持続と別の札を使う種類の全部の枚数を数える式が、M1 の正しい王国を拒むことを示した（Vassal は残らず、Outpost は1人1ターンに1枚）。上限では、もう区別の要らない記録を数に落とす。落とせる記録がなければ、`enter_play` は何もせず `None` を返す（テスト `enter_play_settles_a_record_or_refuses_when_every_record_is_pinned`）。その時に札を使わない扱いにするかは、ターンの単位が決める。 |
| 長く脇に置く記録 | 4 | ルールから。Mouse の札 1 と Inheritance（1人1回）2。満杯なら `Move::Inherit` は何もしない（テスト `inherit_refuses_when_the_kept_aside_records_are_full`）。 |
| 表向きの脇の群 | 数で持つ | 溢れない。1人に同時に開く群は1つという仮定（M1 の Library、Bandit、War、Famine）。 |
| このターンの使用の数 `Turn::played` | 255 で止まる | 読む側は「初めての使用か」だけを見るので、止まっても答えは変わらない。 |
| `PlayRef::gen`、`InPlay::next_seq` | `u8` で巡回 | panic しない。1つの記録が 256 回使い回されると、古い参照が一致しうる。後の作業。 |

追加ターンの列。M1 で追加ターンを与えるのは Outpost と Possession だけである。1ターンに得た追加ターンは、ターンが終わった時に、Outpost のターン、Possession のターンの順で列の最後に入り、最後の項目とプレイヤーと種類が同じなら数を足す。この手順を、2人、1ターンに Outpost を使うか使わないか、Possession を 0 から 4 回使う、という抽象の型にして、30 ターンまでの全部の並びを幅優先で調べる単体テストを書いた（`turn.rs` の `extra_turn_queue_model_never_passes_three_entries`。エンジンの中身ではなく規則の型を調べる）。最も長い列は 3 項目である。同じ型を Python で書いた下書きでは、3 項目に最短の 2 ターンで届いた（1 回）。1ターン目に P0 が Possession を2回使い、2ターン目（P1 の Possession のターン）に P1 が Outpost と Possession を1回ずつ使うと、列は（P1 の Possession のターン 1）、（P1 の Outpost のターン）、（P0 の Possession のターン）になる。容量の 4 に届く並びは、この型の中では見つからなかった。型に入れていないこと（後の拡張の追加ターン、ゲームの終わり）は調べていない。

B が上限に届かせた最小の状態が、今どうなるか。どれも設計の意図で、動かしていない。

- 保留効果 25 個（10 枚の Caravan を 10 枚の Throne Room で2回ずつ、5 枚の Band of Misfits が Supply の Caravan を使う）: 25 個は全部同じ値なので、数 25 の1項目になる設計である。
- 追加ターン（Possession を Throne Room で重ねる）: 同じ項目の数になる設計である。別のターンに予約されたものの順は Q-0011。
- 山札の上の既知の札 17 枚（Bureaucrat を 17 回、引かずに）: 山札の位置の列に 17 個の分かった位置が積まれる設計である。列は総枚数まで持てる。
- 手放せない場の記録: B の計算では、前の `pinned_bound` の式は M1 の正しい王国で 64 を超える。今の式は、受け入れる 12 種についての 1 である。場に残る種類を受け入れる単位が決め直す。

種類の上限を上げる費用。`Counts` は1種類につき1バイトで、状態には 23 個ある（プレイヤーごとに 9 個、Supply、廃棄置き場、場の数の部分 2 個、`Turn::played`）。上限を 63 から 127 にすると、`Counts` で約 1,470 バイト、`KindTable` で約 190 バイト増え、山札の位置は 1 バイトに収まらなくなる（計算、測っていない）。

## ルールの仮定の表

核の型かターンの構造に効くものだけを並べる。確認はルールブックの文字起こしを読んだもの。

| # | 仮定 | 結果 | 出典 | 設計への影響 |
|---|---|---|---|---|
| 1 | 手札の枚数、捨て札の一番上、場、廃棄置き場は公開。脇は原則として公開。自分の山札は数えられる | 確認。案 B は捨て札の一番上を持たず、Clean-up の捨て札を全部隠すとしていた | Dominion2nd p.9 | `Own::discard_top` を足した。Clean-up 後の一番上は Q-0004 |
| 2 | 足りない時は捨て札をシャッフルして下に置いてから行う | 確認。前の回の「1枚ずつ取り、空でシャッフルしても同じ」は、見る、公開、捨てる、廃棄で誤り（B の第2回） | Dominion2nd p.8 | 山札から取る動詞全部で、残りの位置を先に固定し、シャッフルした札をその下に置く |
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
| 17 | 「他の各プレイヤーが次の Hex を受ける」は1枚の Hex に全員が従う | 確認。案 B は犠牲者ごとに Hex を引いていた | Dominion-Nocturne-Rules p.3 | `Step::HexOthers` |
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
| 31 | 何枚かを一度に捨てる時、一番上以外は見せなくてよく、枚数は公開 | 確認 | Dominion2nd p.7、p.12 | `Vis::TopOnly`。サイトのログは Q-0009 |
| 32 | Buy フェイズの始めに効く State は、最初の財宝より前に効く | 確認。前の回のコードは財宝の後に窓を開いていた | Dominion-Nocturne-Rules p.10、Dominion2nd p.5 | `BuyPhaseStart` の窓を Action フェイズの終わりに開く |
| 33 | The River's Gift の1枚は、Clean-up で次の手札を引いた後に引く | 確認。前の回のコードは保留効果を先に消していた | Dominion-Nocturne-Rules p.11 | `TurnEnd` の窓を、引いた後、保留効果が消える前に開く |
| 34 | 酒場の札は、同じ時点に何枚でも呼べる | 確認。前の回は窓の使用済みの印が2枚目を止めていた | Dominion-Adventures-Rules p.5 | 酒場の源に使用済みの印を付けない |
| 35 | Trait が指示を2回たどる時、Way を使ったなら Way は2回たどらない | 確認 | DomPlunder p.8 | `TraitRule::follow` は札の指示だけに効く |
| 36 | 何枚かを一度に廃棄する時は、全部を先に動かし、起きることを後で解決する | 確認 | Dominion-Rules-DarkAges p.3、p.6 | 一括の廃棄の後、札ごとに廃棄の窓を開く。札をまたいだ順の選択は後の作業 |
| 37 | 何枚かを一度に捨てる時と Clean-up で、どの札を上にするか | 確認。ルールブックはプレイヤーに任せ、手札を場の札の下に隠してよいとする。統括の裁定（偶然）と食い違う | Dominion2nd p.5、p.7 | 裁定に従い、捨てた札から `Chance` で選ぶ。Q-0004、Q-0009 |
| 38 | 捨て札の順番は保たなくてよく、一番上だけが公開 | 確認 | Dominion2nd p.9 | 探した後の一番上は、どの札が動いたかによらず `Chance` |
| 39 | Outpost と Possession を同じターンに使うと Outpost のターンが先。別のターンに予約されたものの間の順 | 前半は確認、後半は見つからない | Dominion-Alchemy-Rules p.5 | `ExtraTurns` の列。Q-0011 |
| 40 | 2面の State は1枚で、面を変える。Deluded と Envious は効いた時に返す。Miserable は終わりに 2 点、Twice Miserable は 4 点を失う | 確認 | Dominion-Nocturne-Rules p.3、p.10、p.11 | `take_state` が裏の面を外す。`return_state`。State の `SCORE` |
| 41 | 3つの Boon は、そのターンの Clean-up まで受けた人の前に残る | 確認 | Dominion-Nocturne-Rules p.3 | `Behavior::KEEP_UNTIL_CLEANUP` |

まとめると、41 項目のうち、ルールブックで確かめたものが 37 ある（31 は第1回、32 から 41 は第2回の直しで足した）。そのうち 8 項目（1、3、9、10、13、17、21、22）は案の仮定と、4 項目（2、32、33、34）は前の回の設計と食い違い、設計を変えた。37 はルールブックが統括の裁定と食い違い、裁定に従って報告した。一部だけ確かめ、残りが見つからないものが 3（5、23、39）、見つからないものが 1（26）である。見つからない部分は [docs/rules/open-questions.md](../rules/open-questions.md) の Q-0005、Q-0007、Q-0008、Q-0011 にした。

カードの単位で決める細部（ここでは決めない）: Way of the Mouse が脇の Duration を使った時に、Way に使った札が残るか。Vassal で使う札がシャッフルで動いた場合。Sentry の2枚の捨ては1枚ずつの捨てで、それぞれ公開になる（何枚かを一度に捨てる扱いにするかは Q-0009 の答えで決める）。Cursed Gold 以外の財宝の自動の可否。

## 書いたカード（77 枚、型の確認だけ）

`engine/src/cards/` の 77 枚は、M1 のカードの全部である。カードを書く人が書く形で、実際の止まった位置と手順を使い、足りない操作の代わりの置き物はない（`grep -rn 'GAP\|todo!' engine/src/cards/` は何も出さない）。どれもコンパイルが通ることだけを確かめ、振る舞いは動かしていない。77 枚全部の振る舞いのテストは、後のカードの単位に属する。効果は書く前にルールブックの文字起こしと照らし、説明は私たちの言葉で書いた。

- 第0回の 8 枚: Village、Militia、Moat、Throne Room、Caravan、Possession、Band of Misfits、Sentry。
- 第1回の 29 枚: Cellar、Chapel、Library、Bureaucrat、Bandit、Mine、Remodel、Artisan、Harbinger、Vassal、Witch、Moneylender、Poacher、Council Room、Merchant、Gardens、Outpost、Ratcatcher、Royal Carriage、Inheritance、Druid、Werewolf、Pooka、Cursed Gold、Way of the Mouse、Reckless、Cheap、Overlord、Tomb。
- 第2回の 40 枚: 12 の Boon（The Earth's Gift、The Field's Gift、The Flame's Gift、The Forest's Gift、The Moon's Gift、The Mountain's Gift、The River's Gift、The Sea's Gift、The Sky's Gift、The Sun's Gift、The Swamp's Gift、The Wind's Gift）、12 の Hex（Bad Omens、Delusion、Envy、Famine、Fear、Greed、Haunting、Locusts、Misery、Plague、Poverty、War）、Hex が与える State のカード2枚（Envious / Deluded、Miserable / Twice Miserable）、Will-o'-Wisp、Copper、Silver、Gold、Estate、Duchy、Province、Curse、Potion、Workshop、Smithy、Festival、Laboratory、Market。

第2回の 40 枚のうち、新しい手順か読み取りが要ったもの。

- Potion: `add_potions`。
- The Field's Gift、The Forest's Gift、The River's Gift: `KEEP_UNTIL_CLEANUP`。The River's Gift はさらに `TurnEnd` の窓の保留効果で、Boon の番号で名前を持つ。
- The Sky's Gift: 「してよい」を `Option<モード>` で聞き、その後に集合を選ぶ。3枚捨てた時だけ Gold。
- The Sun's Gift: 山札の上の分かった位置から選ぶ集合（`Loc::DeckTop`）、一括の捨て、`place_known` で1つずつ順を決める。
- Will-o'-Wisp: `reveal_in_place` と `top_to_hand`。
- Bad Omens: `discard_to_deck_shown` と `reveal_discard`。
- Famine: `discard_aside_of` と `shuffle_aside_into_deck`。
- Delusion、Envy、Misery と2枚の State: `Live::Held`、`return_state`、裏の面を外す `take_state`、State の `SCORE`。
- Silver と Gold: `Flag::EnviousTreasure` を読む（前の回からある）。

## 後の作業（記録だけ）

直さず、後の単位で扱うもの。第2回の直しの回で、B の第2回の「待てるもの」、大きさを減らす案、最初に測るもの、A の「検証と呼ぶ前に動かすもの」を足した。

- レビュー B の第1回の「待てるもの」: Castles のための `Runs` の 8（+96 バイト）。Ruins、Knights、Loot のような混ぜた非 Supply の山を引く `Chance` の形（公開の API に効く）。Divine Wind の途中で増える種類。`Autoplay` の「最後に出す」の順。サイトのログからの再生の埋め戻し。種類の順を `CardId` で決めること。全カードから名前を選ぶ決定と `Legal::MAX`。`PlayRef::gen` と `next_seq` の幅。タイミングごとのトリガーの印と、`selected` と `possessed_trash` を1つにして 128 バイト減らすこと。観測とサンプリングを見る側の決定点で定義すると、公開の文書に書くこと。
- Possession の所有者に見えるもの（B の指摘）: 「所有者は所有された人が見るものを見る」を字のとおりに取ると、所有者は相手の捨て札の中身と、相手だけが見た山札の上を知ってしまう。Dominion-Alchemy-Rules の PDF 5 ページ目はそのターンに見るカードとカードの効果で見るものを、Dominion2nd の PDF 9 ページ目は捨て札を調べないことを言う。所有者はそのターンの Clean-up で相手の次の手札を見るので、その後の `hand_seen` は手札全部になる。`Vis::Owner` は操る人にも数える。Q-0010 にした。
- 再生（B の指摘）: G5 の別の乱数だけではサイトのログを再生できない。観測の単位で、抜けた結果は札のない出来事として位置を残す形にした（`Event::Drew { card: None }`）。相手がログに出ない札を後で使った時点で、`Script` は `Mismatch::Draw` を記録する。ログを読む道具が、後の公開の出来事から隠れた引きを埋め戻し、最後まで見えない札だけに別の乱数を使う必要がある。見る、公開する、山札から捨てる時の `Chance::card` の呼び出しも、ログの別の動詞と対応させる。
- 性能の見積もり（B の見積もり、測っていない）: 単純な使用1回は、試作の 1 手 38.8 ns の 1.2 から 3 倍。窓の確認をタイミングごとの印で行えば 1.2 から 1.5 倍、種類を走査すれば 2 から 3 倍。状態で最も大きいのはフレームのスタックである。最初に測るもの: Village、Smithy、財宝の王国で、決定1回あたりの ns と、決定ごとのフレームと窓の数。実際の対局途中の `State` の `let b = a;`。窓の走査と `legal()` に使う時間の割合。
- レビュー B の第2回の「待てるもの」:
  - 保留効果をまとめる鍵に「熟した」印を足す。登録した時点を鍵が持たないので、持ち主のターンの始めの窓の中で登録した効果が、熟した効果とまとまり、1ターン早く動く。ターンの始めに札を使う M1 のカードはない。
  - 保留効果のホストが持つ脇の札（Haven、Gear、Archive、Crypt、Cargo Ship）。大きさ 0 のフレームでは持てず、相手から隠す必要もある。
  - 山札の見えない部分の「見た」数。今は、シャッフルや Famine の混ぜ込みで、相手が捨て札について知っていたことが区別のない `pool` になる。知識は失うが、漏れはない。
  - 下の大きさを減らす案（合わせて約 1,000 バイト、保証は変わらない）。
  - 方策が相手の決定の種類を見るなら、Library の飛ばす決定と、Sentry の自動の順は、札の種類を漏らす。
  - 山札の `len` より後の位置を初期の値に戻す。導いた等しさは 320 個全部を比べる。区画の単位で行った（テスト `deck_positions_past_its_length_are_reset_so_equal_games_compare_equal`）。
  - 種類で持つ `Fired::moved` は札を見失えない（後の Watchtower）。
  - 第1回の一覧はそのまま残り、急ぐものはない。Tribute と `PLAN_CAP` の問題は、`Steps` の上限をなくしたので消えた。Mint は Famine と同じ種別で絞った一括の移動を使える。
- 大きさを減らす案（B の第2回。値は今の大きさから計算し、測っていない）:
  - フレームのスタック 1,345 = 96 × 14 + 1。フレームが 14 バイトなのは、`Window` が 64 ビットの使用済みの集合と 8 ビットを持つからである。使用済みの集合を開いている窓ごとの小さな別の表に移すと、最大のフレームは約 11 バイト（`Step` は 9 バイトと測った）になり、スタックは 96 × 11 + 1 = 1,057 で、約 288 バイトから別の表の分を引いた分だけ減る。96 が要るかは1段の費用で決まる。
  - 保留効果 674 = 24 × 28 + 2。項目は 14 バイトの `Frame` を丸ごと持つが、後のフレームは大きさ 0 なので、（カード、変種）の数バイトで足りる。項目が 16 バイトなら表は 24 × 16 + 1 = 385 バイトで、約 289 バイト減る。
  - 場の記録 1,215 = 64 × 17 + 126 + 1。`live`、`busy`、`unaffected` を1バイトにまとめると 64 × 2 = 128 バイト減る。`keeps` と `settled` は要る。
  - 1人の `Own` 892 は、`Counts`（63 バイト）8 個と 386 バイトの山札と捨て札の一番上である。`selected` と `possessed_trash` を1つにすると、2人で 126 バイト減る。
  - M1 の対局は約 22 種類を使う。種類の上限を型の引数にして 32 にすると、23 個の `Counts` で 31 × 23 = 713 バイト、`KindTable` で約 93 バイト、合わせて約 806 バイト減る。
  - 複製と部分の複製。`let b = a;` はいつも 5,734 バイトを写し、`Copy` は少なく写せない。見出しと生きている前の部分だけを写す別の関数は、等しさとハッシュが死んだ項目を無視する時だけ作れる。山札の `len` より後と、場の記録の割り当ては、生きている前の部分という形をしていない。
- 最初に測るもの（B の第2回）: 実際の対局途中の `State` の `let b = a;`（5,732 バイト。審査役の代わりの速さで約 85 ns と見積もり、測っていない。実行のループの単位で、その複製を共有のマシンで暫定に 1 回 53.9 ns と測った）。M1 の乱数の対局の決定点での、生きているスタックの深さ、場の記録、保留効果の項目、山札の長さの分布。Village、Smithy、財宝の王国で、決定1回あたりの ns を、試作の 38.8 ns と比べる。
- 検証と呼ぶ前にカーネルの単位が動かすもの（A の第2回）: 本物のループと `Zones::apply` を乱数の対局で動かし、毎手 `census` を確かめる。見る側自身の決定点での観測とサンプリングの往復。ログからの再生。実際の王国での準備の拒否（`stack_bound`、`pending_bound`、`pinned_bound`、山札の総枚数）。77 枚の全部のフックで、書く手順の数と、それが積むスタックの深さを測る道具（`Steps` に上限がないので、測る対象はスタックの深さになる）。カードの振る舞いのテスト。複製の時間の測定。実行のループの単位で、本物のループと毎手の `census`、シードと手からの再生、準備の上限、複製の時間（暫定）を、準備が受け入れる 12 種について動かした。観測とサンプリングの往復とログからの再生は、観測の単位で動かした。カードの振る舞いのテストは残る。
- PR 16 のレビューが後の単位に残したもの:
  - `auto_single` が有効で、両方のプレイヤーのどの決定にも合法手が1つしかない対局では、実行のループが `step` から戻らない。この単位の 12 種では起きない（どの山札にも初期の Copper 7 枚が残り、何も廃棄されない）。初期の Copper を廃棄できるカードが入ると届く。エンジンは、この時に永久に回らない形を持つ必要がある。テストと自己検査の引く回数の上限は、この形を見つけて失敗にするだけで、エンジンの決まりではない。基本セットの単位で直した（`docs/rules/turn-structure.md` の A1）。
  - エンジンは、いつも P0 から始める（「実行のループの単位で決めたこと」）。まとめて進める環境は、エージェントの席を自分で無作為に決める必要がある。
  - プロファイル（暫定。PR 16 のレビュー役が共有のマシンで測ったもので、この単位は測り直していない）: `CARGO_PROFILE_RELEASE_DEBUG=2 cargo build --release --locked --example speed` で作り、`speed 40000 1000` を `sample <pid> 8` で採った（自身の時間のサンプル 6,096）。外側から数えたサンプル 6,132 のうち、合法手の一覧を作る時間（`State::legal` と `Paused::legal`）が 42.9% で、そのうち呼び出し側の `legal()` が 1,108（18%）、残りは実行のループ自身の一覧である。合法手を1回の決定で2回作っている。`TreasureAnswer::each` が 37.0%、`BuyAnswer::each` が 16.7% だった。決定の多くは財宝を1枚出す決定である。レビュー役の自己検査（シード 4242、Uniform）で、Copper の使用が 10,093,195 回、決定が 17,213,076 回だった。速さの単位は、種類ごとの `Zones::count` の呼び出しを減らすことから始められる。
- カードを別の crate に移す（B の第2回）: `pub(crate)` のものがカードから見えなくなり、封印が網羅になる。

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

核の型を変えるもの: 手札や捨て札で同じ種類を区別するカード、63 を超える種類（ADR 0010 の見直しの条件）。混ぜた非 Supply の山（Loot、Ruins、Knights）を `Chance` で引く形は、プレイヤーに属する `DrawEvent` と `Event::Drew` を変える。Omen と Prophecy の Divine Wind は、準備で決めた種類と容量の確認を対局の途中で変える。

## サイズの測り方

`cd engine && cargo test --locked -- --nocapture sizes` を1回実行した出力。型が同じなら値は変わらない。

| 型 | 案 B（審査役の測定） | 第0回 | 第1回 | 今 |
|---|---:|---:|---:|---:|
| `State` | 2,860 | 4,672 | 5,848 | 5,734 |
| `Frame`（最大のフレーム） | 11 | 13 | 14 | 14 |
| `Zones` | 1,839 | 2,547 | 3,380 | 3,360 |
| `Own` | 474 | 620 | 900 | 892 |
| `InPlay` | 481 | 945 | 1,217 | 1,215 |
| `PendingEffect` | 16 | 24 | 32 | 28 |
| `Observation` | 2,926 | 4,744 | 5,920 | 5,866 |

案 B の値は審査役の報告（`.orchestrate/dominion-engine/reports/m1-arch-judge.md`、リポジトリの外）から、第0回と第1回の値はそれぞれの回の設計文書から取った。今の値の内訳は `Deck` 386、`Played` 17、`Pending` 674、`Stack` 1,345、`KindTable` 192、`Turn` 80、`ExtraTurns` 16、`Step` 9。第1回からの変化は、種類の上限を 63 にした分（`Counts` が 1 バイトずつ小さい）、`HostSet` をバイトの配列にして揃えの詰め物がなくなった分（`PendingEffect` 32 から 28）、追加ターンを列にした分（4 から 16）である。実行のループの単位で、`KindTable` に2つの印（窓の候補を数えるかと、Night フェイズの決定を置くか）を足し、190 から 192 になった。観測の単位で、`Observation` に、相手の手札と捨て札の隠れた枚数（2 バイトずつ）と、自分の山札の見ていない位置の種類ごとの枚数（63 バイト）を足し、5,796 から 5,864 になった。基本セットの単位で、`Turn` に2つの印（このターンに決定を返したかと、このターンの最初の決定を返すか、A1）を足し、`Turn` が 78 から 80、`State` が 5,732 から 5,734 になった。2つの単位を合わせた木で、`Observation` は 5,866 である（`State` の2バイトの分）。

2,860 バイトからの増分 2,872 バイトの内訳。測った型の大きさから計算した。

| 欄 | 案 B | 今 | 差 | 理由 |
|---|---:|---:|---:|---|
| フレームのスタック | 353（32 × 11 + 1） | 1,345（96 × 14 + 1） | +992 | 入れ子の使用のための深さ 96。窓が `Source` と `About` を持ち、フレームが 14 バイトになった |
| 場の記録 `InPlay` | 481 | 1,215 | +734 | 記録を 48 から 64 に（B4）。記録ごとの `keeps`（G2）。数に落とした札の `settled` |
| 2人の `Own` | 948 | 1,784 | +836 | 山札の位置の列（1人 386 バイト、B4）。`selected`、`possessed_trash` の数。捨て札の一番上 |
| 保留効果 | 385（24 × 16 + 1） | 674（24 × 28 + 2） | +289 | 数、寿命、`HostSet`、場に残すだけの項目を表す `Option` |
| `Turn` ほか | 693 | 714 | +21 | `Turn::played`（63 バイト）と印。追加ターンの列。長く脇に置く記録を 16 から 4 に |

最後の行の「ほか」は、`State` から上の4つを引いた残りで、`KindTable`、`Landscapes`、`FateDecks`、`Tokens`、`Supply`、廃棄置き場などを含む。

複製の時間は、実行のループの単位で暫定の値を測った（「実行のループとターンで確かめたこと」の速さ）。
