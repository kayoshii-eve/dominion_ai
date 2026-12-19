# エンジンの設計（M1）

M1 で作るエンジンの型と骨格の設計を記録する。型、関数の形、モジュールの割り当ては `engine/` にある。決定の要点は [ADR 0010](../adr/0010-engine-architecture.md) にある。

ルールブックは `sources/rulebooks/text/` の文字起こしを、その場で読んだ。ページは PDF のページ順（文字起こしの改ページで数えた番号）で書く。ルールは私たちの言葉で書き、文面は写さない。

この文書が書くエンジンの振る舞いは、断りがない限り動いている。各節の「確かめたこと」には、何を確かめるテストと検査があるかを書き、動かした結果として書くものにはコマンドを添える。`engine/src` に `todo!()` は残っていない。

## 問題

エンジンは決定点ごとに止まり、止まった位置をデータとして状態に持つ（ADR 0004）。探索のために状態を何百万回も複製し、プレイヤーごとに見えるものだけを返し、人間の対局ログを再生する。これから多くの作業者が、数百枚のカードを別々に書く。形を決めにくくしている制約は次のとおり。

- 試作の複製は 299.2 ns で、69.3% がアロケータだった（`docs/research/language-prototype-measurements.md`）。区画ごとにヒープを持っていた。
- 試作では、止まった位置が、その決定で出した手を全部処理するかをコンパイラが確かめなかった。漏れは実行時の panic で、乱数のエージェントは Possession まで届かなかった。
- 探索は、本物の対局の未来（山札の順番、乱数の状態）を読んではいけない。
- 人間のログは山札の順番ではなく、引いたカードの順番を記録する。しかも相手が普通に引いたカードは出ない（[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0003）。
- 複数枚を選ぶ決定の粒度は、AI の行動空間を決める（`docs/brief.md`）。

## 使い方（呼び出し側から見た形）

型より先に書き、型をこれに合わせた。同じコードが `engine/examples/caller.rs` にあり（G4）、CI が最後まで動かす。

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

**状態は1つの `Copy` の値である。** `State`（`engine/src/state.rs`）は、全部の区画を固定長の配列か固定容量の列で持つ。複製は `let b = a;` のメモリコピーで、`Vec` や `Box` の欄を足すと derive が通らない（E0204）。大きさは 11,316 バイト、最大のフレームは 15 バイト（上限 `FRAME_MAX` は 16）（下の「サイズの測り方」）。

**区画は種類ごとの枚数で持つ。** 手札、捨て札、Supply、廃棄置き場、脇の群は `Counts`（種類ごとの枚数、63 バイト）である。山札は、1枚ごとの位置の列（下が先頭、上が末尾）で、各位置は「分かった種類と、誰が見たか」か「不明」を持つ。不明の位置の札は、誰かが引くか見る時に、`pool`（不明な位置の種類ごとの数）から `Chance` が決める。分かった札は山札のどこにでも置ける。捨て札の一番上は公開なので（Dominion2nd の PDF 9 ページ目）、`Own::discard_top` に1枚分を持つ。場のカードは1枚ずつの記録で持つ。

**乱数は状態の外から渡す。** `State::step(choice, &mut dyn Chance)`。エンジンはシャッフルしない。山札の不明な位置から1枚取る時に、`Chance` がどれかを決める。順番を誰も見ていない間は、1枚ずつ残りから一様に選ぶのと、先にシャッフルするのとは同じ分布になる。

**止まった位置は、型で答えの決まった構造体である。** カードの止まった位置は `Decide`（決定を待つ）、`Selects`（集合を選ぶのを待つ）、`Then`（先の手順の後に続く）、`After`（直前の手順の結果を受け取る）、`Later`（後のタイミングで動く保留効果）のどれかを、そのカードについて実装する（`impl Decide<ThroneRoom> for Choose`）。`Decide::Answer` が答えの型を決め、合法手の一覧と、呼び出し側の手の解読は、同じ `among`、`Answer::parse`、`allows` を通る。

**フックと手順はカードの印を持つ。** `Hook<'_, C>` と `Plan<'_, C>` は、どのカードのものかを型に持つ。あるカードのフックを別のカードのフックに渡すと型が合わず（E0308）、別のカードやエンジンの止まった位置を積むと trait の境界が満たされない（E0277）。札を使う手順（`play`、`replay`、`play_supply`、`play_aside`、`become_card`）は、カードが `PlaysCards` を宣言した時だけ `Plan` にある（E0599）。登録表はその宣言を読む（`Impl::plays_cards`）。`after` は手順が返す `Did` の関数なので、手順の直後にしか書けない。

**効果は手順の列を書き、エンジンが書いた順に実行する（G1）。** フックは `Hook`（フック開始時の状態を読むだけ）を受け取り、`Hook::plan` で `Plan` に変えて手順を足す。`plan` は `Hook` を消費するので、手順を書いた後に状態を読むコードはコンパイルが通らない（E0382）。フックが返ると、エンジンは手順を逆順にスタックに積み、書いた順に1つずつ、開く窓も含めて最後まで実行する。積む順はテスト `plan_runs_in_written_order` が、取り出して実行するループは自己検査と下のルールのテストが確かめる（「実行のループとターンで確かめたこと」）。

1つの手順の流れは3ファイルで追える。`frame.rs`（実行のループ）から `cards/<カード>.rs`（フックと手順）、そして `turn.rs`（手順の実装）である。

型が守る不変条件。`engine/check_mutations.sh` は、それぞれを破る書き方の代表を1つずつ入れた写しがコンパイルできないことを確かめる。書き方を網羅したのではない。守るのは書き間違いで、わざと破る書き手への証明ではない（下の「検査の限界」）。

- 状態にヒープがない: `#[derive(Copy)]`（E0204）。
- 止まった位置が、自分の出した手を全部処理する: 答えの型が止まった位置ごとに決まる。モードの列挙を増やすと `match` が網羅でなくなる（E0004）。
- 登録漏れがない: 登録表、カードの定数、種別から要るフックの確認は、`build.rs` が `data/cards` と `src/cards/` から作る。手で保つ一覧はない。
- カードのコードが区画を直接変えない: `State` の欄は `cards/` から見えない（E0616）。
- 選択の集合を2回使わず、偽造もしない: `Selection` は複製できず、作れるのは `card.rs` の `pick_answer` だけである（E0382、E0599、E0451）。`pick_answer` を呼ぶには `Steps` が要り、`Steps` を作れるのはエンジンだけである。
- カードのコードは `Me`、`Slot`、`Player`、`CardId` を作れず、エンジンの決定を尋ねられない（E0599、E0423、E0277）。`PlayRef` を作る変異は入れていない（欄が隠れていることは `Me` と同じ仕組み）。
- あるカードが別のカードのフックを動かせない（E0308、E0624）。札を使う手順は宣言が要る（E0599）。反応は攻撃側の札を場に留められない（E0308）。`after` は手順の後にしか書けない（E0599）。`unsafe` は書けない（`forbid(unsafe_code)`）。

公開する面は小さい。`Kingdom::start`、`State::{status, decision, legal, step, observe}`、`Observation::{determinize, legal, decision, size, known, deck_position, unknown, unreached}`、`Chance`、`replay`、`VecEnv`。フレームのスタック、区画の配置、誰が何を見たか、ターンの構造、窓、乱数を使う時点は、どれも外から見えない（`pub(crate)` 以下）。

行動空間は `Choice::Card(CardId) | Mode(u8) | Stop` で、`Choice::index` は 0 から 791 である。モードが 0 から 7、Stop が 8、カード番号 `c` が `9 + c` になる（A1）。モードと Stop を先に置いたので、`ids.txt` にカードを足しても、どの番号も動かない。カードの数は 783 で、合計は 792 である。テストは最後のカード（番号 782）が 791 になることも確かめるので、番号の付け替えはそこでも落ちる。カード番号は `data/cards/ids.txt` の行で決まり、追記しかできない（F3）。決定の種類 `DecisionKind` は、尋ねたカードの番号と、そのカードの `frames!` の中の位置で、どちらも手で番号を振らない。最後のモード 7 は Debt の返済（`Choice::PAY_DEBT`）に取ってあり、どの決定でも同じ意味である（下の「Overlord と Debt の単位」）。そのため、カードとフェイズの決定が使えるモードは 8 つのうち 7 つで、`modes!` の定数の検査が 8 つ目を拒む。

## 統合の決定

土台は案 B である。統括の読みと、案を伏せた審査役の点（B 24、A 21）が一致した。理由は次のとおり。

- 状態は `Copy` でヒープがなく、未来（生成器、山札の順番）を持たない。大きさは案 B の 2,860 バイトに対し、案 A は 6,352 バイトだった。どちらも審査役が各案の骨格で測った、設計を決めた時の値である。今の `State` の大きさは下の「サイズの測り方」にある。
- 情報の型は、プレイヤーごとの種類の数と「見た」印で、サンプリングは見る側の知識を守る。
- 行動空間は全カード共通のカード番号で、番号の意味が王国によって変わらない。
- 止まった位置ごとに型があり、答えの型が止まった位置で決まる。フックは種別に照らして確かめる。

案 A から移したもの（G）と、土台の直し（F）。「実装した」は、動いていて、テストか検査が守っているという意味である。

- G1 効果の順番: 実装した。フックは状態を読むだけで、`Plan` に手順を足す。引く、捨てる、公開する、見る、獲得する、廃棄する、使う、脇に置く、尋ねる、と +アクション などの数の増減も手順である。数も手順にしたのは、後の拡張で数の増減に割り込むもの（-1 コインのトークン、Possession で所有者に回る Debt）があるからと、全部を手順にすると「書いた順が実行の順」に例外がなくなるからである。引く手順は途中のシャッフルで止まれる（`When::Shuffle` の窓）。持続の効果の登録だけは手順にしない。誰も割り込めず、フックが返るまで誰にも見えないからである。`#![deny(unused_must_use)]` を付けた。
- G2 場に残る理由: 実装した。場の記録ごとの `keeps`（その札が残る限り残る札の集合）と、保留効果ごとの `hosts`。Throne Room と Royal Carriage は `Plan::play` などに自分を渡して、明示的に登録する（Band of Misfits は、Q-0020 の答え B により登録しない。下の「Band of Misfits の単位」）。スタックからは導かない。Vassal は自分を渡さないので残らない。（2025 年 2 月のエラッタのページによれば、現行の Band of Misfits は持続カードを使えず、持続カードの効果のホストにならない。ページから読んだことで、作っていない。下の「PR 21 の第2回のレビューの後で直したこと」）
- G3 複数枚の選択: 実装した。呼び出し側には、1種類か Stop を1つずつ、非減少の順で出す。ループはエンジンが持ち、カードは `Selects` で集合を頼み、`Selection` を1回だけ受け取る。集合が届かなければならない枚数（実効の最小）は、`min` と `max` と、源にあって `allows` が認める札の数の、一番小さいものである。`max` に達していない間、ある種類を出すのは、その種類以上でまだ選んでいない認められた札（その種類を含む）で、`min` と認められた札の数の小さい方（`pick_legal` の `need`）に届く時だけである。Stop は、集合が `need` に達してから出す。`min` が `max` 以下なら `need` が実効の最小で、どの選び方でも集合は実効の最小より小さくは閉じず、大きさが実効の最小から `max` までの認められた札の集合には、どれもちょうど1つの選び方で届く（`frame.rs` の `pick_legal`。テスト `the_legal_lists_reach_each_set_of_allowed_size_once` が、ランダムな源、最小、最大、`allows` でこれを確かめる）。自己検査は、閉じた集合が実効の最小より小さければ失敗にする（`Steps::closed_set` が数え、`check_end` が報告する）。`min` が `max` を超える仕様をもつカードはない。そのときも `need` は `min` を読むので、Stop は出さず、集合は `max` で、`min` に届かずに閉じる。届くのは、どの選びも `need` 枚を手の届く所に残す、`max` 枚の集合だけである（Copper、Estate、Smithy 2 枚の手札、`min` 3、`max` 2 では、Smithy 2 枚の集合に届かない）。自己検査は、この閉じ方を最小に届かないものとして数える（動かすカードがないので失敗にならない）。`min` が 1 以上で源に認められた札がない時、合法手は空ではなく `[Stop]` になる。決定が呼び出し側に戻りうる（`auto_single` を無効にした時と、最初の決定を手が1つでも返す規則の時）。基本セットのカードはここに届かない（Militia は手札が3枚を超える時だけ、Poacher の `min` は手札の枚数で抑えられる）。テスト `no_admitted_card_leaves_only_stop` がこれを固定している。
- G4 呼び出し側の例: 実装した。`engine/examples/caller.rs`。
- G5 引きの抜けたログの再生: 観測の単位で実装した。札のない `Drew` と `Top` を `fallback_seed` の乱数で答える（「観測、サンプリング、ログ（観測の単位）」）。これだけではサイトのログを再生できない（後の作業の「再生」）。引きの抜けたログは、全部の選択を持つ記録から札だけを抜いたもので、一人のプレイヤーの視点のログではない（「ログと再生」の最初の項）。
- G6 誰の手番かによる種別: 実装した。`State::types_of(slot)`。Estate は、Inheritance を買ったプレイヤーのターンの間だけ、どこにあっても Action と Command を足される。Supply の山についての問い（準備の王国の確かめ）と対局の終わりの問いは印刷された種別（`info`）を読む（下の「Inheritance の単位」）。
- G7 1つしか手のない決定: 実装した。`Rules::auto_single`（既定で有効）。`Rules` は状態とログに入る。有効でも、決定を1つも返さなかったターンの次のターンでは、最初の決定を手が1つでも返す。1ターンに多くて1回で、`step` は2ターン以内に戻る（`docs/rules/turn-structure.md` の A1）。
- F1 Band of Misfits と Overlord: 実装した。`Me` に `host`（場に残る札）と `this`（「この札」が指すもの）を分けた。Band of Misfits は `Plan::play_supply`（Dominion-Rules-DarkAges の PDF 5 ページ目）。Overlord も単位 4 から `Plan::play_supply` を使う（Q-0007。手元の Empires のルールブックの「なる」形 `Plan::become_card` と `acts_as` は消した）。2025 年 2 月のエラッタのページは、現行の Band of Misfits と Overlord が選べるのを持続でないカードだけにする（Q-0007 に記録）。Band of Misfits の動かし方は下の「Band of Misfits の単位」にある。
- F2 Reckless: 実装した。`EngineFrame::Playing { me, follow }` で、1回の使用の中で指示を2回たどる。値は Trait のカード `Reckless` の `TraitRule` が持つ。
- F3 カード番号の固定: 実装した。`data/cards/ids.txt`、`tools/cards/validate.py`。`origin/main` の写しとの比較は CI が行う（`ci/checks/30-engine.sh`）。
- F4 容量: 型と扱いを決めた。下の容量の表で、準備で拒否する上限のうち `stack_bound`、`pending_bound`、`pinned_bound` の3つは、実行のループの単位が、準備の受け入れる種類について導いて測った（容量の表）。
- F5 観測の型: 実装した。`Observation` は `State` と別の型で、`step` に渡せない。
- F6 フレームに隠れたカードを持たない: この前提はやめた。Library の `Skip` のように、フレームは相手の見ていない札を持ってよい。その代わり、札を名指す欄ごとに誰が知ってよいかを型で宣言し、宣言しないとコンパイルできない（`frame::Holds`、下の「フレームが持つ札と二つの世界の検査（統合の単位）」）。観測とサンプリングはどの決定点でも定義し、観測は宣言どおりに隠す。往復の確認（`observe(determinize(observe(s, p)), p) == observe(s, p)`）は、どの決定点でも両方の見る側について行う。
- F7 Possession の獲得: `Step::Gain` の中で、Possession された人の獲得を所有者の捨て札に行き先ごと変える（Dominion-Alchemy-Rules の PDF 5 ページ目）。試金石の第1群の単位で動かした（下の「試金石の第1群」の節）。

捨てたもの。案 A の `Hosting` フレームからホストを導く方法、王国の中の番号の行動空間、山札をシャッフルして順番を持つ方法、`Scripted` のための2本目のシャッフル。案 B の `Window::used` の3枠は集合にし、Throne Room の `Again` はエンジンの `Step::Play { times }` にまとめた。

## 動詞と手順の決め事（B1 から B10）

- B1 移動の動詞: 下の「移動の動詞と見た印」。
- B2 トリガーの名前: 窓の答えと `Fired` は `Source`（区画の札、ランドスケープ、State、保留効果）で名前を持つ。酒場マットの札は、窓が選ぶと `fire` が呼ぶ。札をマットから場に、自分の場の記録を持たせて出し、その `Me` を `Fired::me` に入れてトリガーを動かす（下の「Ratcatcher の単位で決めたこと」）。獲得、廃棄、捨てる時の窓は、動いた札を `Fired::moved` に入れる。
- B3 Clean-up の後の捨て札の一番上: 捨てた札から `Chance` で選ぶ。何も場から捨てないターンに手札の最も大きい種類が見える穴を避けるためである。Q-0004 に結びつけた仮定である。
- B4 容量の panic: 下の容量の表。
- B5 足りない手順と読み取り: 下の「M1 が動かす仕組みの通し」と、`Plan` と `State` の該当する関数。
- B6 カードの API の封印: 下の「カードの API の封印」。
- B7 `PLAYS_CARDS`: 型の宣言（`PlaysCards`）にした。呼び出しの文字列から導く形は、書き方で外れるのでやめた。
- B8 断る答え: Stop だけにした。「してよい」の選択は `Option<Slot>` か `Option<モード>` で答える。`build.rs` は断る意味のよくある名前（Stop、No、Pass など）のモードを拒むが、これは名前の lint で、意味は読めない。
- B9 付属の種類: `Behavior::COMPANIONS`（Heirloom と、獲得する非 Supply の山）を、準備が読む唯一の場所にした。
- B10 「そうしたら」と一括の手順: `after` の続きが直前の手順の `Outcome`（動いた枚数と最後の札）を受け取る。結果は手順からその続きへ直接渡り、間の窓で別の手順が走っても書き換わらない。枚数が状態で決まる移動は、一括の手順（`discard_selected`、`trash_selected`、`discard_aside`、`deck_to_discard`）か、自分を積み直す続き（Library）で書く。

## 型を変える決定

封印と山札と保留効果の型。

- 山札の位置の符号: 種類の上限 `MAX_KINDS` を 64 から 63 にした。不明の印 `0xFF` は「種類 63 を両方が見た」の符号なので、63 番の種類がなければ、どの分かった位置もこの値にならない。全部の種類と全部の「見た」の値を回すテスト `deck_cell_never_reads_as_unknown` を足した。
- `Played::keeps`: 8 個の配列をやめ、場の記録の集合 `HostSet`（64 ビット）にした。場の記録は 64 なので、何枚の Royal Carriage が同じ札を残しても溢れない。`HostSet` はバイトの配列で持ち、`Played` と `PendingEffect` に揃えの詰め物を足さない。
- Sentry: 見た札がその位置にある時だけ、運命を選べる（`FateOf::allows`）。山札と捨て札を合わせて1枚しかなければ、2つ目の決定は合法な手がなく終わる（Dominion2nd の PDF 8 ページ目、14 ページ目）。順番は `swap_top` をやめ、`place_known` で下の札を上に上げる。

型か書いたルールを変える決定。ページは各項の括弧に書いた。

- 窓の時点: Buy フェイズの始めの窓は、Action フェイズが終わった時、最初の財宝の決定の前に開く（`ActionPhase::resume`）。ターンの終わりの窓は、Clean-up で引いた後、このターンの保留効果が消える前に開く（Dominion-Nocturne-Rules の PDF 10 ページ目、11 ページ目）。
- 窓の源: 酒場マットの札は窓で使用済みの印を付けない。マットの枚数が上限になるので、2枚の Ratcatcher を同じ窓で呼べる（Dominion-Adventures-Rules の PDF 5 ページ目）。場に残すだけの保留効果（`hold_until_next_turn`）は窓に出ない。Outpost はこれを使い、次のターンの始めに何もしない。
- 保留効果の名前: `Source::Pending` は保留効果の表の番号で、決定では登録したカードの番号で表す。Boon が登録した保留効果（The River's Gift）も名前を持てる。
- Inheritance: Estate は脇の札の能力を得ない。使う時、窓の候補、Duration の判定は、どれも Estate 自身のフックを読む（`State::behavior`。前の `behavior_of` は消した）。Estate の `PLAY` が、使ったプレイヤーの脇の札を置いたまま使う。
- 見え方: 手札から山札の上は、いつも持ち主だけ。公開してから置く（Bureaucrat）のは別の動詞 `reveal_topdeck` にした。捨て札を探した後の新しい一番上は、どの札が動いたかによらず `Chance` で決める。何枚かを一度に捨てた時と Clean-up の一番上は、捨てた札の中から `Chance` で決める。プレイヤーの選択でも、種類の番号の最も大きい札でもない。仮定として Q-0004 と Q-0009 に書いた。ルールブック（Dominion2nd の PDF 5 ページ目、7 ページ目）は、どの札を上にするかをプレイヤーに任せている。偶然の一番上は、ルールブックが許す並べ方の1つだが、手札の札を場の札の下に隠す選択をプレイヤーから取り上げる。裁定に従い、この違いを報告した。
- 山札: 山札から札を取る動詞は全部、山札が足りない時、残りの位置の種類を先に固定し、シャッフルした札をその下に置く（Dominion2nd の PDF 8 ページ目、`zones.rs` の説明）。
- 追加ターン: プレイヤーと種類ごとの数をやめ、順番を持つ列（プレイヤー、種類、数）にした（`ExtraTurns`）。容量と、満杯の時の扱いは下の容量の表にある。別のターンに予約された Possession のターンの順は Q-0011 でユーザーに聞いた（予約された順と答えがあった）。
- 準備の上限: `stack_bound`、`pending_bound`、`pinned_bound` は、実際のフレームから導き、乱数の対局で深さと表の使用を測って決めた（容量の表）。
- 2つの裁定: Trait が指示を2回たどる時、Way は2回たどらない。Way は指示の代わりなので、2回目の対象がない（DomPlunder の PDF 8 ページ目）。何枚かを一度に廃棄する時は、全部を先に動かし、廃棄で起きることをその後に解決する（Dominion-Rules-DarkAges の PDF 3 ページ目、6 ページ目）。エンジンは、全部を動かした後、札ごとに1つの廃棄の窓を開く。札をまたいで解決の順を選ぶことは後の作業で、M1 の Tomb では結果が変わらない。

ターンの手順は `docs/rules/turn-structure.md` に、窓ごとに番号を振って書いた。

カードの API。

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

- 封印は書き間違いへの守りで、わざと破る書き手への保証ではない。止まる道と、残る道。
  - `pick_answer` は `pub(crate)` で、`State` は `Copy` なので、カードは状態の写しを作れる。破る道は、写しと `Steps::default()` で `pick_answer` を呼び、2つ目の `Selection` を作るものだった。`Steps` の `Default` を外し、作る関数を `kernel` の中だけにしたので、この道は通らない（変異 `card_runs_a_hook_through_the_registry` が同じ壁 E0624 を確かめる）。
  - `unsafe { core::mem::zeroed::<Selection>() }`: `#![forbid(unsafe_code)]` で通らない（変異 `unsafe_in_a_card`）。
  - `Slot::default()`、`Boon::default()`、`Hex::default()`、`Player(9)`: `Default` を外し、欄を隠した（変異 `slot_default`、`player_from_a_number`）。
  - 残る道: カードは同じ crate にあるので、隠していない `pub(crate)` のものは全部呼べる。カードを別の crate に移すまで、封印は網羅の証明ではない。
- `build.rs` の断る名前の確認は名前の lint で、`Skip` や `Keep` のような別の名前は通り、本当の選択肢の `Nothing` は拒まれる。意味は読めない。
- `PlaysCards` を宣言して札を使わないカードは、準備の上限を大きくするだけで、誤りにはならない。宣言のない札を使う手順はコンパイルが通らない。
- crate の `dead_code` と `unused_variables` の許可は外してある。`-D warnings` は、`Hook` や `Me` を無視するフック、誰も呼ばない関数、使わない変数・import・フィールド・列挙子を落とす。まだ見つからないものが4つある。
  - 書き手が `_` を付けた引数。
  - `#[expect(dead_code)]` の下のもの。項目に付けたものと、`ids.rs` の生成したカード表の全体を1つで覆うものがある。`expect` を付けた項目を使い始めると「this lint expectation is unfulfilled」で、警告を拒む check（`-D warnings`）が落ちる（それなしでは警告だけ）ので、属性を外す単位は、そのときにビルドが教える。
  - `holds!( .. drawn { field: owner, EXPR })` の `EXPR` の中の未使用の変数。
  - `card.rs` のマクロの4つの狭い `allow(unused_variables ..)` の下の、マクロ内部の引数。
- Attack と Duration の種別は、フックを要求しない。`attack_others` を呼ばない Attack や、後の効果を登録しない Duration もコンパイルが通る。
- `plan` の前に読んだ値は、先の手順が走った後には古い。「引いた後の手札の枚数」を `plan` の前に読むと、引く前の枚数になる。コンパイラは止めない。後の値は続き（`then`、`after`）で読む。
- `h.plan();` だけの文はコンパイルが通らないが、`let _p = h.plan();` は通る。
- 1つのフックが書く手順の数に上限はない。`Steps` は 32 個を超えるとヒープに移る。本当の上限はフレームの積み（`STACK_CAP`）で、`Steps::flush` が実行時に確かめ、超えれば容量の表の行を名指しして止まる。準備でこれを届かなくする `stack_bound` は、受け入れる種類について導いて測った（容量の表）。
- 必須の `Slot` の決定に合法な手がない時、そのフレームは何もせずに終わる。その `resume` に書いた手順は走らない。決定の有無にかかわらず走らせる手順は、決定の後にフックの中で書く（Bandit の捨てる手順）。

## 移動の動詞と見た印

`Zones::apply` の動詞の全部を `engine/src/zones.rs` の `Move` に決めた（B1）。見え方は動詞が決め、カードは選ばない。見え方は前の移動によっても変わらない。場に入る移動は `Move` ではなく `Zones::enter_play` で行う（場の記録の番号を返すため）。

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
| Inheritance | Supply から長く脇に置く記録へ（Estate のトークンの下） | 公開 |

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

- 状態は 11,316 バイトで、案 B の 2,860 バイトの約 4 倍である。内訳は下の「サイズの測り方」の表にある。代わりに、山札の位置、場の記録、保留効果、追加ターンの容量に、上限での扱いが決まり、入れ子の使用とその残る理由を表せる。複製の時間は、今の大きさでは測り直していない。
- 同じ種類のカードを区別しない区画を受け入れる。代わりに状態が小さく、山札の順番が引くまで存在せず、ログの再生が1枚ずつの引きでできる。
- 複数枚の選択は決定の数が増える（Militia で2枚捨てるなら2回）。代わりに行動空間が 792 の固定長で、組み合わせごとに道が1本になる。
- 全部の効果が手順なので、フックの中で自分の手順の結果を読めない。読むには続きを登録する。代わりに、書いた順が実行の順になり、後の拡張で割り込みや置き換えの窓を足しても、カードの形が変わらない。
- `State` は生成器を持たないので、呼び出し側が `Chance` を隣に持つ。代わりに、探索が本物の未来を読めず、記録、再生、シードの対局が同じ `step` を通る。
- エンジンのモジュールを `kernel` の下に置いたので、パスが1段深い。`lib.rs` が各モジュールを crate の根に出し直すので、コードは `crate::turn::Step` のまま書ける。
- カードの止まった位置は、どのカードのものかを型に書く（`impl Decide<ThroneRoom> for Choose`、`Hook<'_, ThroneRoom>`）。書く量は増えるが、別のカードのフックや止まった位置を使う書き間違いがコンパイルで止まる。

## 比べた別の形

- カードをデータにして、効果を解釈器で動かす。採らなかった。カードの中身をコンパイラが確かめられず、Possession や Band of Misfits のたびに命令が増える。
- 答えのログから効果を毎回やり直す。カードは読みやすいが、止まるたびにスナップショットが要り、Library のような繰り返しで再実行が二乗になる。
- フックが状態を直接変え、`Flow` を返す形（案 B のまま）。採らなかった。即時の操作と積む操作が混ざり、2行を入れ替えても通って、実行の順が変わった（審査役の確認）。

## 未決の問いと危険

- 区画を種類の数で持つ前提は、全カードで成り立つか。手札や捨て札で同じ種類を1枚ずつ区別するカードが来たら、区画の形を変える（ADR 0010 の見直しの条件）。
- Clean-up の後の捨て札の一番上（Q-0004）、Reaction の再使用（Q-0005）、Overlord の文面（Q-0007）、コストの比べ方（Q-0008）、何枚かを一度に捨てた時のログ（Q-0009）、Possession の「2回続けての追加ターン」の数え方（Q-0017）。Possession の所有者に見えるもの（Q-0010）と、別のターンに予約された追加ターンの順（Q-0011）は、2026-12-16 にユーザーが答えた。
- `types_of` と `cost_of` に、Inheritance、Trait、コストの減少を全部入れないと、選択の絞り込みと購入がずれる。
- 準備の拒否（容量の表）のうち、`stack_bound`、`pending_bound`、`pinned_bound` は、基本セットの 33 種と試金石の第1群の4種（Caravan、Outpost、Possession、Potion）について導いた。場に残る種類と場に残すだけの項目は、試金石の第1群の単位が式を広げて測り直した。酒場マットの札は Ratcatcher の単位が `RUNS` の `starts` に入れて測った（下の「Ratcatcher の単位で確かめたこと」）。ランドスケープのトリガーを受け入れる時に、その単位が式を広げて測り直す。

## 区画と乱数で確かめたこと

`zones.rs`、`chance.rs`、`ids.rs` のテストは `cd engine && cargo test --locked` で動き、どれもシードを固定しているので、同じ結果になる。

- 枚数が保たれる: 2人戦、24 種類、305 枚の区画で、1,000 個のシードから 120 回ずつ、合わせて 120,000 回の合法な移動を乱数で選んだ。`Move` の全部の動詞と `enter_play` が、それぞれ 1,000 回以上入る。毎回、`census` が準備の数と等しいこと、見た印が本当の数を超えないこと、山札の不明な位置の数が `pool` の枚数と等しいこと、`len` より後の位置が不明の印であること、捨て札に札がある時だけ一番上があり、それが捨て札にあることを確かめた（テスト `random_legal_moves_conserve_every_card`）。札が元の場所にない移動は、区画も `Chance` も変えない（テスト `moves_whose_card_is_gone_change_nothing`）。回数は `cargo test --locked --lib -- --nocapture random_legal moves_whose` が表示する。
- 動詞の表: 上の表の行ごとに1つのテストがあり、名前は `row_` と行の最初の列である。元と先の枚数、誰が知るか、両方の区画の見た印を確かめる。
- 山札の決まり: 分かった位置を上から順に引く。見た位置は後で同じ札として引かれる。2枚の山札に4枚を求めると、2枚を先に固定し、シャッフルした札をその下に置く（山札から取る 8 つの動詞で）。シャッフルは相手が捨て札について見たことを消す。`len` より後の位置を不明の印に戻すので、同じ局面の2つの状態は等しい。
- 引きの分布: 3 Copper、2 Silver、1 Gold の不明な山札を 60,000 回引き切り、位置ごとの種類の数と、最初の2枚の種類の組の数が、二項分布の期待値から標準偏差の 5 倍以内にあることを確かめた。27 個の数のどれかが正しい実装で外れる確率は、和の上界で 1.6e-5 以下である（テスト `the_lazy_draw_has_the_distribution_of_a_shuffle`）。
- 乱数: 生成器は SplitMix64（Steele、Lea、Flood の OOPSLA 2014 の論文と、Vigna の参照実装 `splitmix64.c`）にした。依存を足さず、どのプラットフォームでも同じ列になる。`rand_xoshiro` の公開のテストにある 50 個の参照値を再現する（テスト `rng_reproduces_the_published_splitmix64_values`）。範囲の乱数は Lemire の掛け算と棄却の方法である。棄却の条件は2つの関数で確かめた。非公開の `below_with` には選んだ入力を直接与える（テスト `below_rejects_exactly_the_surplus_inputs`、n = 3 と 2^63 + 1）。公開の `Rng::below` には、最初の値が選んだ入力になる種を作って通し、積の下半分が 0、しきい値の下、しきい値、その上、n − 1、n になる 22 個の場合で、結果と読んだ値の数を独立の Python の実装と比べる（テスト `below_rejects_exactly_the_inputs_lemire_s_method_rejects`）。`Rng::below` の値そのものも、9 個の n で同じ Python の実装と比べる（テスト `rng_and_below_match_an_independent_reference`）。3 × 2^30 の範囲で 300,000 回引いて偏りがないことを測った。Boon と Hex は、立っているビットから一様に選ぶ。12 個の番号の空でない部分集合の全部で、選んだ番号が集合の中にあることも確かめた。
- 見た印が漏らさないこと: 公開の履歴が同じで、隠れた札だけが違う2つの局面で同じ移動を続け、相手に見えるものが違った所で止める。それまでの間、相手の印は2つの局面で等しい（テスト `marks_never_tell_apart_two_worlds_the_other_player_cannot`。`reveal` を含む）。`reveal` で同じ種類を2回見せた手札が、その種類を1枚持つか2枚持つかで印が変わらないことは、テスト `showing_one_kind_twice_proves_one_copy_whatever_the_hand_holds` が確かめる。比べた回数は `cargo test --locked --lib -- --nocapture marks_never` が表示する。
- 枚数が保たれる、別の選び方: 3 から 6 種類の小さな対局で、合法かどうかを問わずどの動詞もどの引数でも選び、選択と場への出入りを間に混ぜても、`census` と上の不変条件が保たれる（テスト `conservation_holds_under_any_verb_with_any_argument`）。回数は `cargo test --locked --lib -- --nocapture any_verb` が表示する。
- 間に見る、山札の上に置く、シャッフルが入っても、引きはシャッフルと同じ分布になる（テスト `looks_a_topdeck_and_a_reshuffle_between_draws_keep_the_distribution_of_a_shuffle`）。
- 一番上の偶然: Clean-up、何枚かを一度に捨てる時、脇の群を捨てる時の一番上は、捨てた札から `Chance` で選ばれ、各種類が持つ枚数の割合で出る（テスト `the_top_after_a_bulk_discard_is_drawn_by_chance_from_the_cards_discarded`）。

## 実行のループとターンで確かめたこと

準備が受け入れる種類は `setup.rs` の `RUNS` が決める。ほかのカードは、準備が `SetupError::NotRunYet` で名指しして拒むので、本体が未完成のカードに対局は届かない（テスト `setup_refuses_every_card_the_loop_does_not_run_by_name`）。

- 自己検査: `engine/src/selfcheck.rs` が、王国ごとに対局を最後まで進める。毎手、`census` が準備の数と等しいこと、区画の不変条件（`Zones::violation`）、フレームの積みが準備の上限以内であること、保留効果の数、選択が残っていないこと、合法手のない決定がないことを確かめる。1手の間にターンが変わらなければ、手から数えた使用の数を、エンジンのこのターンの使用の数（`Turn::played`）と比べる。終わった対局では、エンジンの得点を札から数え直した値と比べる。エージェントは、一様な乱数（`Uniform`）と、払える中で最も高い札を買う（`Greedy`）の2つである。偶数番の対局は `Rules::auto_single` を有効に、奇数番は無効にする。打ち切りのターン数は自己検査の値で、エンジンの決まりではない。CI は `cd engine && cargo run --quiet --release --locked --example selfcheck -- 2000 200 1 1000` を動かす（`ci/checks/32-engine-games.sh`）。
- 再生: 自己検査は、全部の対局について、シードと記録した手から再生した最後の状態が元と等しいことと、途中の決定点で写した状態を別の手で最後まで進めても元の状態が変わらないことを確かめる（出力の行 `replay games=… replays_equal=… copies_independent=…`）。
- 準備の上限（容量の表の3行）: `stack_bound` は `setup.rs` の `stack_bound_of` が、ループの積むフレームから種類ごとに導く。`plan` は、テスト `each_hook_writes_the_frames_setup_counts` がフックを実際に動かして数え、上限が最も深い種類に従うことはテスト `the_stack_bound_follows_the_deepest_kind` が守る。自己検査は、測った最大が上限を超えれば失敗にする。値と測った最大は容量の表にある。
- ルールのテスト（`turn.rs` の `rules` と `setup.rs` のテスト。ルールブックのページをコメントに書いた）: 初期の山札と手札、2人戦の山の大きさ、Province の山が空になったターンの終わりでの終了、Supply の山が3つ空なら終わり2つなら続くこと、得点と同点の決まり、1ターンの Action、Buy、コインの数、Clean-up の捨てと引き、まとめて出すモードが自動で出してよい財宝だけを出すこと。
- 決定のテスト: Action、財宝、購入の決定について、窓は候補がなければ決定にならない。それぞれで、合法手の一覧、拒まれる手が状態を変えないこと、各合法手が受け入れられることを確かめた（テスト `the_action_decision`、`the_treasure_decision`、`the_buy_decision`）。`auto_single` を無効にすると1つしか手のない決定が返ることも、`the_action_decision` が確かめる。
- 受け入れるカードが通らない道: 集合を選ぶ決定（`pick_legal`、`apply_pick`）と、`after` への結果の受け渡し（`Deliver`）とカード自身の決定は、準備の確認を通さずに作った対局で、Cellar と Vassal を使って確かめた（テスト `a_set_pick_runs_one_kind_per_decision_in_non_decreasing_order`、`an_after_frame_receives_the_outcome_of_the_step_above_it`）。カードの振る舞いのテストではなく、ループのテストである。追加ターンの列 `ExtraTurns::end_turn` は、獲得したターンを全部残すか、捨てたと数えることを、並びを変えて確かめる（テスト `end_turn_keeps_every_turn_earned_or_counts_it_dropped`、`a_full_queue_counts_the_turn_dropped`）。
- 次のテストが、ルール・決定・自己検査の誤りを落とす。
  - ルール（`turn.rs` の `rules`）: 使わなかった Action、Buy、コインが次のターンに残らないこと（`unused_actions_buys_and_coins_are_gone_at_the_next_turn`）。コストと等しいコインで買え、1 少ないと買えないこと（`a_card_is_bought_with_coins_equal_to_its_cost_and_not_one_less`）。Province が1枚残るターンでは続き、0 枚で終わること（`one_province_left_goes_on_and_none_left_ends_the_game`）。Copper の山も空の山に数えること（`the_copper_pile_counts_among_the_three_empty_piles`）。Night の決定は Night の種類がある時だけ出ること（`the_night_decision_appears_only_with_a_night_kind`。準備の確認を通さずに Werewolf を入れて作り、使わない）。
  - 決定: `Legal::write_mask` が、届く3種類の決定で、行動の空間の全部の番号について合法手の一覧と答えの道に一致し、空間の外に書かないこと（`the_mask_matches_the_legal_list_and_the_answer_path`）。
  - 自己検査（`selfcheck.rs`）: 確認ごとに、壊した状態を渡すと失敗を報告すること。census の不一致、区画の不変条件、スタックと保留効果の上限、残った選択、合法手のない決定、使用の数の不一致、得点の数え直し、固定される場の記録の上限。区画の不変条件はどの動詞でも壊せないので、`zones.rs` にテスト専用の `break_discard_top` を足した。複製の確認は、写しと元を同じ手で進めて比べ、別の手で最後まで進めた写しの後に元を保存した写しと比べる（`State` は `Copy` なので、写しを進めて元が変わらないことは、保存した写しとの比較でしか確かめられない）。
  - 引く回数の上限: 終わらない対局は、実行のループの中で回り続け、`step` が戻らない。テストと自己検査は、引く回数に上限を持つ乱数（`selfcheck::Capped`）を使い、上限を超えるとメッセージ付きで panic する。上限はテストの値（10,000 枚）と、自己検査の値（打ち切りのターン数 + 2 に `DECK_CAP` を掛けた数）で、エンジンの決まりではない。ターンを進めるテストの補助（`until`）も、50 手で失敗する。この上限が終わらない対局を捕まえるのは、引き続ける間だけである。引かずに回り続ける対局は、基本セットの単位で入れたエンジンの決まり（`docs/rules/turn-structure.md` の A1）で `step` が2ターン以内に戻るようになり、自己検査の打ち切りのターン数が捕まえる。テストのビルドでは、実行のループの1回の実行が 10,000 回回っても呼び出し側への決定に届かなければ、メッセージ付きで panic する（`frame.rs` の `TEST_PASSES`）。A1 が働かない、Attack のループが相手を何度も回る、といった引かずに回り続ける誤りは、テストを止めずに失敗させる。release のビルドの自己検査には入らない。

## 実行のループの単位で決めたこと

- 候補のない窓は、Stop も出さずに閉じ、決定にならない（`docs/rules/turn-structure.md` の W7）。`Option<Source>` の答えの候補は、窓そのものから数える（`Among` を `Window` にした）。
- フェイズの決定は、答えた時に次のフェイズを積む。決定の種類は `Asker::Turn(フェイズ)` で、番号はフェイズの決定が 0、窓が 1、Way の選択が 2 である。
- エンジンのフレーム: `SetPhase`、`UseAction`、`Pay`、`PlayAll`、`NextPlay`、`CleanupDiscard`、`Fire`。まとめて出すモードは `PlayAll` が1枚ずつ使って自分を積み直すので、何枚出してもスタックは1段で済む。
- 使用が終わると（`NextPlay` で残りの回数が 0 の時）、場の記録の使用中の印を外す。外さないと、記録が数に落ちない。
- 引く手順は、山札が足りず捨て札に札がある時、先にシャッフルしてシャッフルの窓を開き、窓の後でもう一度動く。何枚かを一度に捨てる手順と廃棄する手順は、動かした後に選択を消す。
- 最初のターンは P0 が行う。ルールブックは最初のプレイヤーを無作為に選ぶ（Dominion2nd の PDF 4 ページ目）。席の割り当てを呼び出し側の乱数で行えば、同じになる。
- 準備は、王国の山が 10 より少ない王国も受け入れる。ルールブックは王国の山を 10 とする（Dominion2nd の PDF 3 ページ目）。
- 保留効果は、登録した順に表に入る。`Steps::flush` が逆順に入れる形はやめた。
- `KingdomRule::generate` は `Result` を返す。`RatedKingdom` は、Q-0001 が答えられるまで `SetupError::RuleUnknown` を返す。`SetupError` に `NotRunYet`、`NotALandscape`、`Duplicate`、`RuleUnknown` を持つ。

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

プレイヤーが知ってよいことは、観測だけである。`GameLog` は観測の元にならず、プレイヤーにもエージェントにも、そのプレイヤーが知っていることとして渡さない。ログには、観測が忘れることが残る（下の「ログと再生」の最初の項）。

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

- ログの位置づけ（PR 17 の3回目のレビューの必須の変更 1。調整役の判断）: `GameLog` は、全部の形も、引いた札を抜いた形（`card: None`）も、対局の完全な記録である。両方のプレイヤーの選択を全部持つ。プレイヤーが人に見せずに答えたことと、公開の行いなしに過ぎる決定での選択も入る。再生と、開発者が対局を読むために使う。プレイヤーにも、エージェントにも、そのプレイヤーが知っていることとして渡さない。プレイヤーが知ってよいことは `Observation` だけである。一人のプレイヤーが見てよいログは、この単位で定義しない。それを最初に要る単位（履歴をモデルに渡す単位、またはサイトのログと合わせる単位）が定義し、下の世界の組で確かめる。
  - 私的な情報を持つ出来事の種類（カードの文面は書かない）。どれも、観測は同じで、ログだけが違う世界の組がある。
    - 反応を出さなかった答え。反応の札を持つが見せなかった世界と、持たない世界で、観測は同じだが、ログには反応の窓での相手の選択（Stop）が片方にだけある。
    - 引いた Action を手札に残した答え（Library の問いでの Stop）。山札の一番上が Action の世界と、そうでない世界で、観測は同じだが、ログには持ち主の選択が片方にだけある。
    - 何枚かを一度に捨てる時の、一番上より下の札（Militia と Cellar）。一番上が同じで、下が違う世界で、観測は同じだが、ログには捨てた札の名前がある。
    - 手札や捨て札から山札の上へ置いた札（Harbinger と Artisan）。置いた札が違う世界で、観測は同じだが、ログには札の名前がある。
  - 上の組は、PR 17 のレビュー役（コメント 7770970329、第3回）が、同じ札の集まりを違う置き方にして作り、見る側の次の自分の決定まで同じ答えで進めたものである。この組はこの単位で再実行していない（レビューから読んだ）。
  - 観測が忘れることとログが覚えることの違いは、上の「止まった決定が相手に教えること」の表の、決定があること自体が示すことと同じ源から来る。まとめて進める環境の単位が、観測を作る決定点を選ぶ時、見てよいログにも同じ規則が要る。
- `Event` は、選択（`Choice`）、山札の札（`Drew`）、捨て札の一番上（`Top`）、Boon と Hex（`Fate`）である。`Chance::card` は `DrawEvent::kind`（`DrawKind::Deck` と `DrawKind::Top`）で2つを分けて聞く。`Script` は、一番上を聞かれた時に山札の札を答えず、`Mismatch::Event` にする。
- `Drew` と `Top` は札を持たなくてよい（`card: None`）。札のない出来事は、そこで札が決まったことだけを言い、`Script` は別の乱数（`fallback_seed`）で答える。別の乱数は、ログにある結果でも毎回1回進める。そのため、シード `s` の乱数で記録したログは、`fallback_seed` が `s` なら、どの結果を抜いても同じ対局に戻る。別のシードでは、ほぼ最後まで届かない。PR 18 のレビュー役が、引きの3つに1つの札を抜き、別のシードで再生した 2,000 局は、1 局も最後まで届かなかった。止まった所は、ログの札が埋めた山札にない（`Mismatch::Draw`）が 1,492 局、選択が合法でなくなった（`Mismatch::Choice`）が 473 局、出来事の種類が合わない（`Mismatch::Event`）が 35 局だった（レビュー役の追跡しないテスト、シード 70000 から 71999）。この単位の数は下の「確かめたこと」にある。
- 前の形の `GameLog::unlogged_draws` と `Script::with_fallback` は外した。痕跡なしに抜けた引きは、同じプレイヤーの次の引きと区別できない。人の対局のログは一人のプレイヤーの視点で書かれたログで、`GameLog` とは別のものである。再生の前に、相手の見えない引き1枚ごとに `Drew` を1つ置き、その札を後の公開の出来事（使った札、捨て札の一番上、公開）から埋める必要がある。別の乱数で埋めると、上のとおり、ログにある札を山札が持たずに止まる。別の乱数は、シードで記録したログを、札を抜いても再生できるようにするだけである。サイトのログを読む道具は後の作業である。
- `replay` は、最初に合わないところを、`events` の中の位置で返す。ログの札がその時点の山札にない（`Mismatch::Draw`）、出来事の種類、プレイヤー、決める人が違う（`Event`）、選択が合法でない（`Choice`）、ログと対局の長さが違う（`Length`）。
- 乱数の源は `DrawEvent::kind` を新しく読めるが、`Rng` は読まない。同じシードの対局は前と同じになる（下の自己検査の数）。

### 確かめたこと

数はどれも1回の実行の出力で、コマンドを添える。テストはシードを固定しているので、同じ結果になる。

- 往復: `cd engine && cargo run --release --locked --example obscheck -- 1500 5 2000 20261216 1000` を HEAD 2f4ae8a で1回実行した。Uniform と Greedy で 1,500 局ずつ、合わせて 3,000 局を最後まで進めた。毎手、両方の見る側について、観測から determinize した状態の census が準備の数と等しいこと、区画の不変条件を破らないこと、その状態の観測がもとの観測と等しいことを確かめた。見る側自身の決定点では、決定と合法手も本物と比べた。出力は `obscheck agent=Uniform games=1500 capped=0 steps=711402 round_trips=1425804 at_own_decision=711402 failures=0 panics=0` と `obscheck agent=Greedy games=1500 capped=0 steps=292244 round_trips=587488 at_own_decision=292244 failures=0 panics=0` である。
- サンプルの対局: 同じ実行で、1局につき乱数で選んだ 5 か所の決定点から、決めるプレイヤーの観測を determinize した状態を最後まで進め、毎手 census と不変条件を確かめた。始めの状態の観測が、もとの観測と等しいことも確かめた。Greedy の短い対局では、選んだ位置に届かないものがある。出力は `playouts from determinized states=7500 steps=3098329 capped=0` と `playouts from determinized states=7094 steps=2885628 capped=0` で、合わせて 14,594 回、panic と失敗は上の行の 0 に入る。
- ログ: 同じ実行で、3,000 局の全部を記録して再生し、最後の状態が等しかった。3 つに 1 つの引きの札を抜いたログも、全部が等しかった。出力は `replays=1500 equal=1500 partial_replays=1500 partial_equal=1500` で、Uniform と Greedy で同じだった。抜いた札を別のシードで埋めた再生は、止まった所を3種類とも数える。レビューの後の HEAD で同じコマンドを1回実行し、`other_seed equal=0 stopped_at_draw=1276 stopped_at_choice=196 stopped_at_event=28 otherwise=0`（Uniform）と `other_seed equal=0 stopped_at_draw=747 stopped_at_choice=753 stopped_at_event=0 otherwise=0`（Greedy）を出した。3,000 局のどれも最後まで届かなかった。書き換えた札、種類の違う出来事、合わない選択、長さの違うログを位置つきで報告することは、`log.rs` のテストが確かめる。
- 二つの世界（漏れがないこと）: 各組は王国、ルール、見る側を共有し、両方の世界で同じ手を選ぶ。見る側の札は両方の世界に共通の乱数から、相手の山札の札は世界ごとの乱数から来るので、相手の手札と山札の並びが違う。相手の手は、両方の世界で合法なものから選ぶ。相手の捨て札の一番上は、捨てた札の中で最も小さい種類にした（比べられる手数を延ばすため）。`obscheck.rs` の `visible` が `observe` を使わずに本物の状態から読む見える区画が等しい間、観測が等しいことを確かめ、最初に違った所で観測も違うことを確かめる。ターン、トークン、保留効果などの公開の数（`counter_differing`）は、区画とは別に読む。これらは公開の出来事でしか変わらないので、見える区画が等しい間に1つでも違えば、隠れた札が公開の数に入ったことになり、検査はその数の名前を挙げて落ちる（下の植えた誤りで確かめた）。レビューの前は、こうした違いを「見る側に見分けられる違い」として数え、落ちなかった。テスト `two_worlds_the_viewer_cannot_tell_apart_observe_the_same` は `two_worlds pairs=1200 compared=252348 equal=252348 told_apart=1033 observations_differ=1033 finished=167` を出した（`cd engine && cargo test --locked -- --nocapture two_worlds_the_viewer`）。上の例の実行では `two_worlds pairs=2000 compared=433315 equal=433315 told_apart=1728 observations_differ=1728 finished=272` だった。公開の数を別に読むようにした後も、同じコマンドは同じ数と `counters_differ=0` を出した。比べた手は、3 種類の決定（Action、財宝、購入）を、見る側が決める時と相手が決める時の両方で通り、12 種のカードの全部が選択に出た（テストが 1,000 回と 100 回を下限に確かめ、出力の `kinds` と `cards` の行が数を出す）。
- 一つの観測から引いた二つの世界: `obscheck.rs` の `sampled_worlds` は、対局を 0 から 159 手のどこかまで進め、一方の観測を2つのシードで determinize し、どちらの観測ももとの観測と等しいことを確かめてから、2つを上と同じやり方で進める（PR 18 のレビュー役のテストを取り込んだ）。相手の隠れた札、相手の見ていない位置、自分の見ていない位置が、初めから配り分けられている。`cd engine && ./target/release/examples/obscheck 1500 5 2000 20261216 1000` は `sampled_worlds pairs=1962 differ_at_start=1723 compared=366433 equal=366433 told_apart=1577 observations_differ=1577 counters_differ=0 finished=385` を出した（1回）。終わった対局で止まった組は数えない（2,000 組のうち 38 組）。テスト `two_samples_of_one_observation_observe_the_same_until_the_viewer_can_tell_them_apart` は 300 組で同じことを確かめる。
- 観測の読み手が全部の札を数えること: 往復の検査は、毎手、両方の見る側について、`known` が区画に置く札と `unknown` が置かない札の和が種類ごとに準備の数と等しいこと、置かない札の数が、相手の手札、山札、捨て札で `size` が数えて `known` が置かない場所の数と等しいことを確かめる（レビュー役の恒等式を取り込んだ）。Possession の廃棄の札は、試金石の第1群の単位で足した `Zone::PossessedTrash` で読み、この式に入る。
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

- ログは観測ではない。`GameLog` は両方のプレイヤーの全部の選択を持ち、観測が忘れる私的な答えを覚えている。プレイヤーにもエージェントにも渡さない（上の「ログと再生」）。
- 止まった決定の種類は、両方に見える。`Rules::auto_single` が有効だと、相手の決定があること自体が手札を映す（Action の決定があれば、手札に Action がある）。これはルールではなくエンジンの決まりから来る。二つの世界の検査は、決定の違いを見る側に見える違いとして扱う。まとめて進める環境の単位が、相手の決定点で観測を作るかを決める。
- 観測の単位では、フレームのスタックをそのまま写した。届くフレームは相手の決定の間に見る側の知らない札を持たない、という前提（F6）による。マージした木で Library の `Skip` がこの前提を破り、二つの世界の検査が予測どおりに落ちた。統合の単位で、フレームが欄ごとに見せる相手を宣言する形に替えた（下の「フレームが持つ札と二つの世界の検査（統合の単位）」）。
- 印は、相手が証明できることの下限である。シャッフルは、相手が捨て札について知っていたことを未知に戻す（区画の単位の「待てるもの」）。そのため、覚えていれば分かることを観測が持たないことがある。漏れはない。
- 自分の山札の、シャッフルで固定された位置が何回かのシャッフルにまたがる時、どの位置がどの回のものかは区別しない（エンジンが持たない）。今のカードでは、固定された位置は同じ引きの中で全部引かれ、決定点に残らない。
- Possession のターンに操る人が相手の手札を見ることは、観測が直接決める。区画の印は、ターンの始めの手札に付かない。
- 二つの世界の検査の「見えるもの」（`obscheck.rs` の `visible`）は、観測の単位の 12 種のカードには足りた。公開される偶然の結果が捨て札の一番上だけだったからである。基本セットでは足りず、統合の単位が、手順から公開の出来事を読む形を足した（下の節）。

## プレイヤーが見るログ（見えるログの単位）

見えるログの単位（ブランチ `m1/visibility-log`）で、一人のプレイヤーが見てよいログ `PlayerLog` を `engine/src/view.rs` に足した。上の「ログと再生」で後の単位に残した定義である。エージェントに渡すのは `Observation` と `PlayerLog` で、`GameLog` は渡さない。

### 形と作り方

- `PlayerLog` は `GameLog` と別の型で、見る側（`viewer`）と `Entry` の列だけを持つ。`GameLog::seen_by(viewer)` が作る。片方を受け取るコードは、もう片方を読めない。
- `GameLog` の出来事は選択と偶然の結果だけで、何が動き、誰が見たかを持たない。そこで `seen_by` は対局を再生し、その間にエンジンが報告する行い（`Journal`）から作る。エンジンは、`Zones::apply` で札を動かすたび、`Zones::enter_play` で札を場に出すたび、札をその場で使うたび（Throne Room の2回目以降の使用と Royal Carriage の再使用は `EngineFrame::NextPlay` と `Step::Replay`、Band of Misfits と Overlord が Supply の札を置いたまま使うのは `Step::PlaySupply`。`turn.rs` の `played_in_place`）、Boon と Hex をめくるたびに、渡された `Chance` の `journal()` に行いを1つ書く。`journal()` の既定は `None` で、その時エンジンが足すのは、1 回の移動、1 回の場に出す行いにつき `journal()` の呼び出し 1 回（動的な呼び出しで、`None` を返すだけ）と、その `Option` の判定だけである。区画の写し、確保、文字列の組み立てはない。呼び出しそのものは `Chance` の中に記録があるので、なくせない。この費用を `speed play 31 10000 1 7` で測った（1 スレッド、同じ状態で 3 回ずつ、呼び出しを外した写しと交互ではなく続けて）。1 秒あたりの決定は、呼び出しがある時 927,346、931,057、931,898、外した時 935,860、940,944、948,056 で、差はおよそ 1%。`State` には何も足していない（`Copy` のまま、大きさも同じ）。記録を `GameLog` の横に別に持つ形は取らなかった。再生は `GameLog` だけで決まるので、再生しながら読めば、記録と食い違うことがない。`GameLog` の公開の形は変わらない（`seen_by` を足しただけ）。
- `Journal` も公開の型だが、外から読む関数を持たない。読むのは `seen_by` だけである。
- 1 手（一つの決定から次の決定まで）の行いのうち、同じプレイヤーの同じ動詞は、最初の位置に 1 つの項目にまとめる（札は並べ替え、枚数は足す）。手をまたいでも、隣り合う同じ項目はまとめる。観測は、1 手で同じ区画に入った札の順も、Throne Room で 2 回使った Bandit がどの札をどちらで公開したかも持たない。二つの世界の検査は、まとめる前の形で、まさにこの違いで落ちた（相手の Possession のターンに引いた 2 枚の順、Bandit が公開した 2 枚の順、Throne Room の Bandit の分け方）。
- 1 手の中の移動の項目は、まとめた後で、動詞の固定の順（`view.rs` の `rank`、順を書いた 1 か所）、同じ動詞ならプレイヤーの順に並べる。行いの起きた順にも、動詞の最初の行いの位置にも従わない。Throne Room で 2 回使った Bandit は、Silver を 1 回目で廃棄する世界と 2 回目で廃棄する世界で、廃棄と捨てる項目の順が逆になる。観測はどちらの回かを持たないので、最初の行いの位置に置くと、観測が等しい二つの世界でログが違ってしまう（`obscheck 3000 5 60000 20262001 1000` の 16248 組目で見つかった。CI の大きさ 500 組には届かない）。順は、1 つの動詞の普通の 1 回の行いが読める順にした（Clean-up、シャッフル、引く、見る・公開、廃棄、獲得、捨てる、山札に置く）。
- 1 手の項目の並び（`sort_moved`）: 位置を持つ項目（札を使う項目と Boon と Hex の項目）が先に、エンジンが行った順に並び、その後にまとめて並べた移動の項目が続く。使うことと Boon と Hex は公開なので、その順も公開である。前は、並べた移動の項目を、移動の項目があった位置に戻していた。この形は、移動が使う項目の間のどこに入ったかを残す。隠れた札の中から見つけた札を使うカード（公開や山札の上から札を見つけて使う）では、その位置が隠れた札の並びで変わりうる（PR 36 の確認のレビュー）。今ある手については、ログは新しい項目とこの並べ替えのほかは前と同じに読める（`view.rs` のテスト `a_step_s_plays_come_first_in_the_engine_s_order_then_its_moves` の 3 つの手：Throne Room で Village、Throne Room で Bandit、Overlord で Supply の Smithy）。

### 表（相手が見るもの）

規則は `view.rs` の `row` の 1 か所にある。札を知る人は、移動の見え方（`Move::vis`）が決める。公開の移動は全員、持ち主だけが見る移動と何枚かを一度に捨てる移動は持ち主と、その持ち主のターンを操る人、隠れた移動（シャッフルなど）は持ち主だけである。札を知る人は項目を全部見る。それ以外の人が見るものを次の表に書く。

| 行い | 札を知らない人が見るもの |
|---|---|
| 自分の選択 | 見る側自身の選択だけが項目になる。相手の選択は項目にならない（反応を出さない答え、Library で札を残す答え、財宝をまとめて出す答えも） |
| 引く、山札を見る、手札から山札に置く、捨て札から山札に置く、捨て札を調べる | 動詞、誰の札か、枚数。捨て札の新しい一番上（変わった時） |
| 何枚かを一度に捨てる（Clean-up、Militia、Cellar、Sentry の 2 枚） | 動詞、枚数、捨て札の一番上 |
| シャッフル、山札全部を捨て札へ、脇の札を山札に混ぜる | 動詞、枚数。捨て札の新しい一番上（捨て札が変わった時。山札全部を捨て札へ、の時） |
| 見た札を山札の上で並べ替える（`PlaceKnown`） | 何も見えない。順は秘密の選択である |
| 公開、獲得、廃棄、表向きの捨て札、場を離れる、脇に置く、Inheritance | 全部（札の名前） |
| Event を買う（`Entry::Bought`） | 全部（誰が、どの Event か）。獲得の項目はない |
| 札を使う（`Entry::Played` と `Play`：場に出す、場にある札をもう一度使う、Supply の札を置いたまま使う）、Boon と Hex | 全部。どの使い方か、Supply から使った時はその札も。Supply から使った札を使ったのは、その前の使う項目の札である（Supply の札を使うのはその札の指示で、自分の使用の直後に走る） |

数について: シャッフルと捨て札を調べる行い（Harbinger）の枚数は、その時の捨て札の枚数である。観測がすでにその枚数を持つ（相手の捨て札は `Observation::size(Zone::Discard(p))`、中身は `masked` の区画の大きさに隠れた枚数の欄 `hidden_discard` を足したもの）ので、ログは新しいことを足さない。

Possession のターンでは、所有者（ターンを操る人）が、操られる人の手札の札、引いた札、山札で見た札、Clean-up で捨てた札を全部見る。シャッフルなど隠れた移動の札は見ない（Q-0010、選択肢 A）。選択は所有者のものなので、所有者のログに入り、操られる人のログには入らない。操られる人は、自分の札の動きを全部見る。

### 確かめたこと

- 漏れがないこと: `obscheck.rs` の二つの世界の検査の 5 つ（`two_worlds`、`sampled_worlds`、`hand_worlds`、`possessed_worlds`、`throne_worlds`）は、1 手進めるごとに、その手で見る側のログに足す項目を両方の世界で作り、観測が等しい手では項目も等しいことを確かめる。比べた数は各行の終わりの `logs_compared` である。
- 作った 4 組（`view.rs` のテスト）: 反応を出さなかった答え（Moat を持つ世界と持たない世界、Witch）、Library で残した札（Village と Estate）、一番上より下の捨て札（Militia で Silver か Gold を捨てる）、山札に置いた札（Artisan で Silver か Gold を置く）。どの組も、見る側の次の決定で観測とログが等しく、隠した札を見せる植えた誤りの下ではログが違う。
- 失うものがないこと: 見る側自身の札の項目は、全部の札を知る人が見る項目と等しく、見る側の選択は全部、順に入る（`the_log_a_player_sees_holds_each_act_of_its_own_in_full`）。相手の選択がないので、見る側のログだけから対局を再生することはできない。そこで、自分の行いが欠けないことを確かめる形にした。
- 再生から作ったログが、対局を進めながら作ったログと等しい。引いた札の 3 つに 1 つを抜いた `GameLog` からも同じログになる（`the_log_a_player_sees_is_derived_from_the_game_log_exactly`）。

### ログが持たないもの

次を、ログは意図して持たない。少なく見せる側の読みである。どれも、見る側が隠れた札について推論できることを変えない。この論拠はレビューの読みで、機械で確かめてはいない。確かめているのは、観測が等しい二つの世界でログが等しいこと（上の二つの世界の検査）だけである。

| 持たないもの | 理由 |
|---|---|
| 1 つの項目の中の順（公開、獲得、捨てる、Possession で見た引いた札）と、Throne Room で 2 回使った札のどちらがどの札を取ったか | 観測が、1 手で 1 つの区画に入った札の順も、2 回の使用の分け方も持たない。持つと、観測が等しい世界でログが違う |
| 1 手の中の項目の順（上の固定の順） | 同じ理由。順は、隠れた札の並びで変わりうる |
| 項目をまとめた時の、途中の捨て札の一番上 | まとめた項目は、後の行いの一番上だけを持つ。途中の一番上は、順が観測に残らないのと同じ理由で、持たない。手の終わりの一番上は観測が持つ |
| 札を獲得した行き先、廃棄や捨てた札の出どころ | 項目は何が動いたかを持ち、動いた先と元の区画の細かさは持たない。見る側が分かるのは、公開の札の名前と枚数までで、隠れた札の名前は足されない |
| Debt を返したこと | 札が動かない。返すと答えた選択（`Choice::PAY_DEBT`）は、返した人自身のログにだけ選択として入り、相手のログには何も入らない。Debt とコインの数は観測が持つ公開の数で、ログはこの公開の事実を落とす |

### 決めたことと限界

- Sentry が捨てる札は、2 枚なら一度に捨てる（Q-0009）。1 枚目を捨てると答えた時、その札は 2 枚目の運命が決まるまで山札の上に残る。2 枚とも捨てるなら、相手は枚数と一番上だけを見る。1 枚だけなら、前と同じく公開で捨てる。
- どちらのログにも項目がないもの: ターンの始まり、+Action などの数、購入と獲得の区別。どれも観測が持つか、観測から分かる。少なく見せる側の読みである。
- 1 手の中の移動の項目の順は、上の固定の順で、実際の順と違うことがある（Clean-up の中で引く、シャッフルする、引く。Cellar は捨てた後に引くが、ログは引く、捨てるの順）。レビューの指摘で、順は 1 手の中の行いの順に依らない固定の順にした。
- 二つの世界の検査は、1 手ずつ項目を比べる。見る側が違いに気づくと組は終わるので、気づく手そのものは比べない。気づく時にだけ起きる漏れは見つからない。表の行は、どれも前後の文脈に依らないので、漏れる行はほかの手でも見つかる（植えた誤りはそれで見つかった）。
- 範囲の外: Python の束縛、ネットワーク向けのログの符号化、まとめて進める API。

### 使う項目の単位で確かめたこと（ブランチ `m1/plays-in-log`）

- CI の大きさ: `selfcheck 2000 200 1 1000` は main（87c4670）と `seconds` の行のほかは同じだった（対局は変わらない）。`obscheck 500 5 1000 1 1000` は既定の組と組 32 の両方で、`seconds` のほかは main と同じだった（`told_apart`、`forgotten`、`unmatched`、`logs_compared` も動かない）。使う行いは公開で、場と使用の数（観測）がすでに読み分けていたので、読みに足した項目で新しく見分けられる組はなかった。
- `obscheck 3000 5 12000 20261995 1000` は終了コード 0 で、`seconds` のほかは main と同じ出力だった。`obscheck 3000 5 12000 20261219 1000` も終了コード 0。
- Supply から使った札が観測に残るのは、ターンの使用の数だけである（テスト `a_supply_play_read_before_the_turn_ends_is_observed_through_the_play_counts`。Village と Harbinger では観測の `turn` が、+Action の数と使用の数で違い、使用の数だけでも違う）。そのターンの中では、Overlord や Band of Misfits が何として使ったかを観測が持つ。次のターンが始まると消える（`supply_pair`、Overlord と Band of Misfits）。
- 速さ（`speed play 32 6000 1 1`、main と頭を交互に3回ずつ、負荷のゲート CLEAR）: 既定のリリースの設定で main 922,396、931,733、934,199、頭 876,663、872,119、877,793 決定毎秒で、約 6% 遅い。呼び出しを全部外した写しも同じだけ遅く（887,470、887,757、894,806）、`obscheck.rs` の変更を外した写しは約 2% 遅い（909,133、908,023、910,165）。どちらも対局の道を変えない。`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` で両方を作り直すと、main 991,870、999,253、1,001,292、頭 979,562、1,002,005、998,213 で差はない。遅さはコード生成の単位の分け方によるもので、足した呼び出しの費用ではない。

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
  - 山札の長さの最大は 95 と 106、1局の札の総数は 270（基本の山 150、初期の山札 20、王国の山 100）。どれも `DECK_CAP`（今は 1024）より小さい。
  - 深さの見本（最も深い使用ではない）: テスト `depth_samples_stay_within_the_derived_bounds` は、Throne Room で Throne Room を使って2枚の Militia をそれぞれ2回使い、4回とも Moat で答える対局と、Library で引いた札を全部脇に置く対局を動かす。`cd engine && cargo test --locked --lib depth_samples -- --nocapture` は、上限（スタック 17、保留効果 0、固定 31）に対し、前者で `stack: 9`、`pinned: 4`、後者で `stack: 5`、`pinned: 1` と表示した。最も深い使用は、下の「PR 17 のレビューの後で直したこと」の連鎖のテストが測る。
  - 準備はどの基本セットの王国も上限で拒まない。最も深い王国（Throne Room、Vassal、Merchant、Moat、Militia、Bandit、Sentry、Poacher、Market、Library）の上限は `worst kingdom bounds: stack 27 pending 2 pinned 61` と表示され、容量の 96、24、64 より小さい（テスト `no_kingdom_of_the_base_set_is_refused_for_a_bound`）。
- ルールのテスト: 26 種の各カードのファイルに、確かめたルールブックのページをコメントに書いたテストがある（合わせて 98 個。`grep -c '#\[test\]' engine/src/cards/dominion/*.rs`）。書いた順の効果、各決定の合法手と拒む手、見る、公開する、隠す札について誰が何を知るか、山札、捨て札、手札、Supply の山が空か足りない時を確かめる。カードをまたぐテストは、Throne Room を Throne Room、Militia、Library、Sentry、Vassal、Moat に使うもの、Moat を4つの Attack それぞれに見せる時と見せない時、手札や山札が空の相手への Attack、2枚の Merchant と最初の Silver、Vassal がアクションとアクションでない札をめくる時、Library の途中で山札が尽きる時、勝利点カードのない手札への Bureaucrat、財宝を 0、1、2 枚めくる Bandit、9、10、29 枚の Gardens である。
- 1つしか手のない決定のループ（A1）: テスト `a_game_of_forced_choices_returns_to_the_caller_and_replays` は、両方のプレイヤーの札が1枚もなく、Copper と Curse の山が空の対局で、`step` が毎回2ターン以内に戻り、同じ状態、乱数、手から再生すると等しい状態になることを確かめる。A1 を外した写しでは、このテストは 60 秒を超えて戻らなかった（`cargo test` の `has been running for over 60 seconds` の表示を見て止めた。1回）。PR 17 のレビューの後、テストのビルドの実行のループの回数の上限で、A1 が働かない写しでもこのテストは止まらずに失敗する（下の「PR 17 のレビューの後で直したこと」の植えた誤り）。
- PR 16 の第2回のレビューの提案 S1 から S6: S1 はテスト `coins_and_buys_left_after_a_purchase_are_gone_at_the_next_turn`、S2 はテスト `the_turn_that_ends_the_game_draws_its_next_hand_and_runs_the_end_of_turn_window_first`、S3 はテスト `run_reports_each_check_that_fails`、S4 はテスト `replay_check_reports_an_unequal_replay_and_an_unequal_step`、S5 は `replay_check` の説明、S6 は「実行のループとターンで確かめたこと」の引く回数の上限の項に書いた。
- 速さ（暫定）: 共有のマシン（Apple M4 Max、16 コア）で、`cd engine && ./target/release/examples/speed 10000 10000000`（`cargo build --release --locked --example speed` でビルド）を HEAD 6f3e2c7 で1回実行した。直前と直後の 1 分の load average は 4.49 と 4.29（`sysctl -n vm.loadavg`）。前の単位と同じ5種の王国で、10,000 局、3,609,448 回の決定を 3.842 秒で進めた（1秒あたり 2,603 局、939,447 回の決定）。5,734 バイトの状態の複製は、1,000 万回で 0.562 秒、1回 56.2 ns だった。決定の数は前の単位の行と同じなので、同じ仕事を測った。どれも1回の測定で、ほかの測定とは比べていない。
- 確かめていないこと: 観測とサンプリング、ログからの再生、まとめて進める環境（別の単位）。酒場マット、ランドスケープ、State の源の解決。場に残る札。Possession のターンの操る人。3人以上の Attack のループ（2人戦だけを扱う）。

## 基本セットの単位で決めたこと

- 窓の源の解決（`turn.rs` の `fire`）: 窓が選んだ源を、窓の下のフレームから `Fired` を作って解決する。手札と場の札のトリガーは、窓が候補に挙げたトリガー（`Window::card_trigger`、同じ時点で札のある区画の最初のもの）を動かす。保留効果は1つ分を表から取り（`Pending::take_one`）、その `later` のフレームに `Fired` を渡す。ランドスケープと State の源は試金石の単位の `todo!()` で、準備がそれらを持つカードを拒むので届かない。酒場マットの札の源は、Ratcatcher の単位で書いた（「Ratcatcher の単位で決めたこと」）。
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
| Library `Skip` | `card`（引いたばかりの Action） | 持ち主と、持ち主のターンを操る人と、その札の山札の位置を見ていた人（試金石の第1群の単位、`Own::drawn_seen`） | Dominion2nd p.13（Library は札を1枚ずつ見て手札に入れるか脇に置く）、p.9（手札の中身は非公開）、Dominion-Alchemy-Rules p.5（操る人は手札を見る）。`drawn` |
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
- Ratcatcher と Royal Carriage（酒場マットの札）、手札の Reaction で自分を公開しないもの: 窓が選んだ源（`Fire` の `Source::Card`）を届かない欄にした。Ratcatcher の単位で決め直した。Ratcatcher の源は決定（廃棄する札）を尋ねるが、その時 `Fire` のフレームはもうスタックにない（`Fire` は動くとトリガーのフレームに替わる）ので、届かない欄のままでよい。窓の `used` も、手札の源が自分を公開しない時は隠す必要がある。酒場の源には印を付けず、印を付けるかを手札の中身で決めないので、`used` は手札について何も示さない（同じ単位で直した。「Ratcatcher の単位で決めたこと」）。
- `PlaySupply`、`Inherit` の札（`Become` は単位 4 で消した）: 計画したまま動いていない手順の札として届かない欄にした。`PlaySupply` は Band of Misfits の単位から動くが、答えのすぐ後に走って決定の時には積みにないので、届かない欄のままにした（届けば観測の検査が数える）。`Step::Call` は Ratcatcher の単位で消した。
- 捨てる時に働くカード（基本セットにはない）: 何枚かを一度に捨てた時の札ごとの窓は、札を名指すので隠す必要がある。今は届かない欄である。
- Possession: 操る人は、持ち主と同じく `drawn` の欄を見る（`sees_as`）。Possession の廃棄の札は `Zone::PossessedTrash` で読む（試金石の第1群の単位）。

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
- (c) 見る側の読み（`obscheck.rs`）は、観測と見た印を読まない。区画を読む `visible` に加えて、各手を `State::step` と同じ実行のループで1フレームずつ進め（`step_seen`）、手順のフレームが動いた時に、その動詞と、前後の区画の枚数から、公開された札を読む。読む出来事は、公開して戻した札（Moat の公開、Bureaucrat が見せて山札に戻す札）、手札全部の公開（Bureaucrat）、山札から公開して廃棄するか捨てた札（Bandit）、表向きに脇に置いた札（Library）、表向きに捨てた札（Vassal、Sentry、Library の脇の札）、廃棄、獲得、捨て札の一番上に出た札、何枚かを一度に捨てた枚数、シャッフル、使った札（同じ手の Clean-up が場から外す札も。見る側のログはその札を残すので、読みも持つ）、Clean-up、フェイズの決定への答え（使った札、財宝をまとめて出す、買った札、フェイズを終える）である。最後のものは、財宝をまとめて出す途中で Silver の窓が止まる時、まとめて出したことが場の札よりも先に見えるからである（Q-0014）。フレームごとの実行は、毎手 `State::step` の結果と比べ、違えば失敗にする。テスト `the_reading_of_the_steps_holds_each_public_event_of_the_base_set` は、各出来事を基本セットのカードで1つずつ起こして読む。
- 読みの比べ方: 同じ手の中で、どの動詞とプレイヤーについても同じ札を見せたなら、順が違っても同じ読みとする。Throne Room で2回使った Bandit が、同じ4枚を2枚ずつ逆の順で公開した組は、知ることが同じだからである（シード 20261216 の 60,000 組で、順まで比べると `two_worlds` の組 12661 で落ちた。一時の出力で調べた）。
- 忘れる組（`forgotten`）: 捨て札に向かう途中で見せた札（公開して捨てた札、捨て札の一番上、何枚かを一度に捨てた枚数）は、同じ手の中で同じプレイヤーのシャッフルが捨て札を山札に入れると、印が証明できなくなる（`zones.rs` の印は下限）。それだけが違って観測が等しい組は、失敗でなく `forgotten` と数える。ほかの違いで観測が等しければ、今までどおり失敗である。テスト `a_shuffle_forgets_only_what_went_to_the_discard_pile_before_it`。札を使うフェイズの答えも、同じ手の中で同じプレイヤーの捨て札のシャッフルが後に続く時は落とす（下の「観測の場の記録（直し 1）」）。使った札（`PLAY`）は、同じ手の中でそのプレイヤーの Clean-up が場から捨て札に移し、その後に同じプレイヤーのシャッフルが続いた時だけ落とす。Clean-up の前のシャッフルでは札はまだ場にあって山札に入っておらず、Clean-up の後も場に残る札（Caravan）は `visible` が読み分けるからである。読みの使う項目は、ログの `Play` と同じ3つの場合を持つ。`PLAY`（場に出す。酒場マットから呼んだ札も、`EngineFrame::Fire` の前後でマットから減った札として読む）、`PLAY_AGAIN`（場にある札をもう一度使う。`EngineFrame::NextPlay` と `Step::Replay` の前後で、そのターンの種類ごとの使用の数 `Turn::played` が増えた札）、`PLAY_SUPPLY`（Supply の札を置いたまま使う。`Step::PlaySupply` の前後で同じく読む）。もう一度使った札は場にある同じ札なので、`PLAY` と同じ決まりで落とす。Supply から使った札（`PLAY_SUPPLY`）は、同じ手の中で後にターンの始まりが続いた時だけ落とす（`step_seen` が `EngineFrame::StartTurn` に置く印 `TURN`）。札は動かないので、使い終わった後に観測に残るのはそのターンの使用の数だけで、それを空にするのは次のターンの始まり（`start_turn` が `Turn` を新しく作る。Outpost のターンも Possession のターンも、誰のターンでも同じ）である。Clean-up は使用の数を消さず、`cleanup_discard` は捨てた後に `TurnEnd` の窓を積むので、その窓かそれより前の Clean-up に決定を持つカードがあれば、手は Clean-up の印の後、ターンの始まりの前で止まり、観測はまだ使用の数を持つ。だから落とす目印は Clean-up ではなくターンの始まりである。今あるカードには、`CleanupStart` にも `TurnEnd` にも決定を持つものがない（`TurnEnd` に書くのは決定のない The River's Gift だけで、Boon はまだ動かない）ので、この違いを対局で示す手は作れない。単体のテスト `a_supply_play_is_forgotten_after_a_turn_start_only` と仕込み `supply_play_forgotten_at_clean_up` は、`forgotten` の決まりが目印に Clean-up でなくターンの始まりを読むことを固定する。目印そのものを置く場所（`step_seen` が `StartTurn` で `TURN` を置くこと）は、`a_supply_play_followed_by_the_next_turn_s_start_is_forgotten` と `the_turn_marker_carries_the_player_of_the_turn_that_starts_after_an_outpost_or_a_possession` が固定する。2つとも、読みの Clean-up、シャッフル、ターンの始まりの印の並びを調べる。印は Clean-up とそのプレイヤーのシャッフルの後に置き、始まるターンのプレイヤー（`start_turn` が作る `Turn::player`）を持つ。普通の次のターンは P1、Outpost の追加のターンは P0、Possession のターンは憑かれた P1 である。仕込み `turn_marker_at_clean_up`（印を `CleanupDiscard` の腕に、Clean-up のプレイヤーで置く）はこの2つのテストが落とす。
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

## PR 17 の3回目のレビューの後で直したこと（第3回の直し）

PR 17 の第3回のレビュー（HEAD dbc20fe、コメント 7770970329）は、観測とサンプルからの漏れも、変わった対局も見つけなかった。必須の変更は3つの文面で、提案のうち、植えた誤りが全部の検査を通った2つをこの回で閉じた。エンジンの振る舞いは変えていない。変えたのはテスト、コメント、検査の台本、文書で、HEAD d727caf からの差の、`engine/src` のテストの外の行は、コメントの行だけである（`git diff -U0 d727caf..HEAD -- engine/src/observe.rs engine/src/log.rs engine/src/turn.rs` の行から、テストの節と `//` で始まる行を除くと、残る行は 0 だった。未追跡の awk）。数は、書き添えたコマンドの1回の実行の出力である。

### 3つの文面

- ログの位置づけ（必須の変更 1）: 上の「ログと再生」の最初の項と、観測の節の「見えるもの」の表の後の段落、「決めたことと限界」の1項、後の作業の1項に書いた。`GameLog`（`log.rs`）と `Event`、`Recorder`、`replay` の説明にも同じことを書いた。レビュー役が挙げた組（コメント 7770970329 の REQUIRED CHANGES 1）は、ログの種類として文書に書いた。この単位ではテストに足していない（見てよいログを定義しないので、確かめる対象がない）。引きの抜けたログを一人の視点のログと読める文を直した（G5 の項と、「ログと再生」の「前の形の」で始まる項の、人のログの文）。
- `State::observe` の説明（必須の変更 2、`observe.rs`）: 「相手の決定のスタックは、エンジンが届くフレームと同じく公開」と言っていた古い前提（F6）を、今成り立つことに書き換えた。フレームは持つ札を `frame::Holds` で宣言し、観測は見る側が知ってはならないものを隠し、届かないと宣言した欄は隠さずに数える。`grep -rn 'F6' engine/src docs/design` は、これを直す前に 6 行を出した。`engine/src` の 2 行（`observe.rs`、`turn.rs`）を直し、文書の 4 行は、前の前提をやめたと書く F6 の項、前の形として書く「決めたことと限界」と統合の単位の「前提を置き換えた」、`state.rs` の説明の直しの記録なので、そのままにした。`turn.rs` の `Outcome` の説明は、F6 を引くのをやめ、`EngineFrame::Deliver` の届かない宣言（`Hidden::unreached`）を指す。
- Q-0014 の分かっていること 3 行目（必須の変更 3）: 場の札が示すのは出した財宝の種類で、まとめて出したことではない。まとめて出したことは、出す財宝が手札に残っていないことも示す。観測が答えを持ち続けないので、観測に違いが出るのが窓で止まった間だけ、という結論は変わらない。理由だけを書き換えた。

### 閉じた2つの穴

- サンプルの欄の検査（提案、植えた誤り O25）: レビュー役の O25（`Fill` が、見る側が P0 の時に引いた札の欄を埋めない）は、前の 269 のテストと例を全部通った。観測は欄を隠し直すので、サンプルを観測し直しても違いが出ない。
  - `obscheck.rs` の往復に、`drawn_fields_are_cards_in_hand` を足した。サンプルのフレームのスタックの引いた札の欄は、どれも、宣言した型を持つ札で、持ち主の手札にあることを確かめる。失敗は `P0 determinized: a drawn card of the frame stack is Copper (declared types held: false, in P1's hand: true)` のように、見る側と札を挙げる。テスト `a_drawn_field_that_is_no_card_of_its_types_in_its_owner_s_hand_fails_the_round_trip` は、本物の状態と、両方の見る側の往復が通ること、欄を Copper や手札にない Action に書き換えると落ちることを確かめる。
  - `observe.rs` の Library のテストに、持ち主を P1、見る側を P0 に入れ替えた2つを足した。`the_card_library_drew_is_hidden_from_the_other_player_with_the_players_swapped` と `a_sample_at_the_other_player_s_library_decision_round_trips_and_steps_with_the_players_swapped` である。元の2つは持ち主を引数にした共通の関数を P0 で呼び、足した2つが P1 で呼ぶ。P1 の番は、P0 の番を Stop で進めて作る（`library_turn`）。
  - 植えた誤り（`git archive` の写しに1つずつ入れ、`cargo test --locked --lib` と `cargo run --release --locked --example obscheck -- 200 2 3000 31415926 1000` を1回ずつ実行した。未追跡の `plant.py`。元の木は変えていない）:
    - O25: 単体テストが 2 つ落ちた（`test result: FAILED. 274 passed; 2 failed`）。`a_sample_at_the_other_player_s_library_decision_round_trips_and_steps_with_the_players_swapped`（`observe.rs:845`、panic の文は `Copper`）と `obscheck_runs_clean_for_both_agents` である。例は終了コード 1 で、`obscheck agent=Uniform games=200 ... failures=10`、`first_failure game 20: P0 determinized: a drawn card of the frame stack is Copper (declared types held: false, in P1's hand: true)`、Greedy は `failures=37` を出した。
    - O24（引いた札を見る側が P1 の時だけ隠す）: 3 つ落ちた（`273 passed; 3 failed`）。入れ替えた2つと `obscheck_runs_clean_for_both_agents` である。入れ替えた隠す方のテストは `P0 did not see which Action was drawn` で落ちた。例は終了コード 1 で、`failures=6`（Uniform）、`first_failure game 44: P0 determinized: its observation differs from the one it came from`、Greedy は `failures=32`。前の木では、レビュー役が読んだとおり、`obscheck_runs_clean_for_both_agents` だけが落ちた（レビューから読んだ。この単位で再実行していない）。
- 読みのテスト（提案、植えた誤り R3 と R10）: `the_reading_of_the_steps_holds_each_public_event_of_the_base_set` に2つの場面を足した。Bureaucrat が、手札に Estate と Duchy を持つ相手に、Estate を山札の上へ戻させる場面は、`reveal onto the deck` を相手の読みに持つこと（`RevealTopdeck`）を確かめ、手札の公開を持たないことも確かめる。Militia が、手札に 5 種類を持つ相手に 2 枚を捨てさせる場面は、`discard together` が、相手に 2 枚動いた1つの読みだけを出すことを確かめる。
  - R3（`reveal onto the deck` の札を空にする）: 読みのテストだけが落ちた（`275 passed; 1 failed`、`obscheck.rs:1623`）。例は終了コード 0 で、レビュー役の記録と同じである。
  - R10（何枚かを一度に捨てた枚数の読みを外す）: 読みのテストだけが落ちた（`275 passed; 1 failed`、`obscheck.rs:1638`）。例は終了コード 0。
  - R3 と R10 を植えても例が通る理由は、この単位で測っていない。レビュー役は、読みの動詞を外す植えは検査を厳しくする向きにしか働かず、漏れの見逃しにならないと読んでいる（CHECKER (c)）。多くは、`visible` が出来事の着く区画をすでに読むので、例に出ない。

### レビューが測ったこと（読んだ。この単位で再実行していない）

コメント 7770970329 から読んだ数である。この単位で再実行したものには、そのコマンドを書いた。

- 手で作った組: 98 の走り、25 の決定の種類（49 組を各 2 つの世界で。レビュー役の追跡しないテスト `cargo test --release --lib zz_pairs -- --ignored --nocapture`）。観測が違うべき組は違い、等しいべき組は等しかった。ログだけが違う組は、上の「ログと再生」に書いた。
- 届かない欄の走査: 4 つの設定（2 つの手の選び方と `auto_single` の両方）で 5,416,053 の決定を調べ、届かない欄を持つ観測は 0 だった（`ZZ_GAMES=3000 ZZ_DET_GAMES=300 ZZ_SEED=7700123 cargo test --release --lib zz_scan -- --ignored --nocapture` が `zz decisions 5416053 unreached_nonzero_observations 0`）。2つ目のシード（`ZZ_SEED=99000123`）は 1,804,838 の決定で 0 だった。
- 棄却の配り直しの回数（相手の決定での determinize）: `samples=542295 redraws_sum=1431 mean=0.0026 max=28`（シード 7700123）と `samples=449253 redraws_sum=1370 mean=0.0030 max=26`（シード 99000123）。最大は Action/1 だった。
- determinize の時間（暫定、共有のマシン）: レビュー役が main（367235a）と HEAD を交互に 3 回ずつ動かした `speed 10000 10000000 1000000` は、main が `ns_per_determinization` 248.3、254.5、251.8、HEAD が 416.1、414.0、420.3 だった（約 250 ns に対して約 417 ns）。観測と複製は変わらない（`ns_per_observation` は HEAD が 285.9 から 290.3、main が 289.4 から 292.3）。理由は、`determinize` が配るたびに止まった決定の `legal()` を呼ぶことで、テストのビルドの分割（`ns_per_deal=415.7 ns_per_determinize=526.0 ns_per_legal=108.5`）では、約 110 ns がその確認だった。測った状態は見る側自身の Action の決定で、そこでは確認が棄却しない。この単位で1回測った値（暫定）は、`./target/release/examples/speed 10000 10000000 1000000` が `ns_per_determinization=416.0`、`ns_per_observation=291.2` で、前後の load average は `{ 5.68 5.89 6.91 }` と `{ 6.48 6.66 7.00 }`（`sysctl -n vm.loadavg`）。この単位は main を測っていない。
- 決定があること自体が相手に教えることの表: 25 種の行を1つずつ確かめた（`zz_scan`、シード 7700123）。表が「教える」とする 14 行（Action/1 と Bureaucrat/1 の両方の設定、`auto_single` が有効な時の Action/0、Treasure/0、Moneylender/0、Throne Room/0、Mine/0、Militia/1、Remodel/0、Poacher/0、Sentry/1、Artisan/1）は、配り直しで除かれる配り方があり、その述語は除かれた配り方と1つ残らず一致し、本物の状態では成り立った。残りの 35 行は 0 だった。見る側の次の自分の決定の観測には、何も残らない。残るのはログだけである（上の「ログと再生」）。
- 公開の数: 大きさは `State` 5,734、`Observation` 5,866 のままである（`cargo test --locked --lib -- --nocapture print_sizes`）。

### 数（この単位）

- `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は終了コード 0。`cargo test --locked` は `test result: ok. 276 passed; 0 failed`（前の 273 に足した 3 つ。文書テストは `2 passed`）。`./check_mutations.sh` は `mutations: 33 of 33 rejected for the stated reason` と `unit tests: 276 passed` を出した。
- 対局は変わらない（release の例）: `selfcheck 100000 2000 20261216 1000` は `selfcheck agent=Uniform games=100000 steps=51550664 decisions=39629238 turns=11871586 capped=0 panics=0 census_failures=0 invariant_failures=0` と Greedy の `steps=38855106 decisions=27427153 turns=7169144`、`selfcheck 50000 1000 4242 1000` は `steps=25832183 decisions=19867152 turns=5945654`（Uniform）と `steps=19470396 decisions=13737452 turns=3587145`（Greedy）を出し、第2回の直しの出力と同じだった。`obscheck 3000 5 60000 20261216 1000` は終了コード 0 で、`steps=1547110 round_trips=3100220`、`steps=1168302 round_trips=2342604`、`two_worlds ... compared=7885707 equal=7885707`、`sampled_worlds ... compared=5615825 equal=5615825`、`hand_worlds ... compared=5123431 equal=5123431` を出した。足した検査は、通れば何も出さず、落ちると `failures` を数える。

### 次の単位へ（この回でしないこと）

- 見る側自身の決定で `determinize` の合法手の確認を省く（上の約 110 ns の大部分）。
- `WorldChance` が相手の捨て札に見せる一番上を、最も小さい種類のままにせず変える（レビュー役の植えた誤り U2 は、4 つの単体テストだけが捕まえる）。
- 届かない欄に届いた時、release の呼び出し側にそれが見えるようにする（`Observation::unreached` は今 `pub(crate)`。サンプルはその札を写す）。
- `drawn` の宣言は、見る側がその札を見ていないことを前提とする。基本セットの外のカードが、山札の上に Action を置き、見る側がその位置を見ると、観測は欄を隠し、`determinize` は別の Action を配るか、手札の隠れた札がなければ panic する。レビュー役がコードから読んだもので、動かしていない。
- 相手の Library の脇に置く道は、二つの世界の検査でほとんど動かない（レビュー役の計数）。相手の山札の一番上を共有する組が要る。
- まとめて進める環境の単位は、決定の存在の表から、観測を作る決定点を選ぶ。どれを選んでも、見てよいログに同じ規則が要る。

## 試金石の第1群（Duration、追加ターン、Possession）の単位

ブランチ `m1/probe-turns` で、Caravan、Outpost、Possession と、Possession が要る Potion を動かした。場に残る札、同じ札の2回の使用、追加ターン、他のプレイヤーが決めるターンの、最初の4枚である。カードごとの裁定は [docs/rules/cards/seaside.md](../rules/cards/seaside.md) と [docs/rules/cards/alchemy.md](../rules/cards/alchemy.md)、ターンの手順は [docs/rules/turn-structure.md](../rules/turn-structure.md) にある。数はどれも、書き添えたコマンドの1回の実行の出力である。

### 動かしたもの

- 準備: `RUNS` に Caravan、Outpost、Possession、Potion の4行を足した。王国カードのコストに Potion があれば、基本の山の後、王国の山の前に Potion の山（16 枚）を置く（Dominion-Alchemy-Rules の PDF 2 ページ目）。そうでない王国の種類の並びは前と同じである。ほかの基本セットの外のカードは、前と同じく名指しして拒む（テスト `setup_refuses_every_card_the_loop_does_not_run_by_name`）。
- Duration: エンジンの道は前の単位で書いてあり、この単位で初めて動いた。後の効果を登録した札は保留効果のホストになり、Clean-up で残る。Throne Room は使った札の `keeps` に入り、ホストを直接使った札だけがホストと一緒に残る（ホストを使った札を使った札は残らない。PR 21 のレビューの後で直した。下の「PR 21 のレビューの後で直したこと」）。同じ値の後の効果は1項目にまとまり、数を持つ。ターンの始めの窓は、そのターンのプレイヤーの項目だけを出し、1回分ずつ解決する。
- Outpost と追加ターンの列: `Flag::OutpostPlayed`、`previous_turn_was_mine`、`CleanupDraw`、`ExtraTurn`、`hold_until_next_turn` を使う。場に残すだけの項目は窓に出ず、持ち主の次のターンの始めに消える。働いた Outpost は追加ターンの Clean-up で捨てる（仮定、Q-0016）。Outpost の条件と3枚の手札は、2023 年のエラッタの回で変えた（下の節）。
- Possession: `Turn::controller` が操る人で、`State::actor` がそれを返す。獲得は行き先によらず操る人の捨て札へ、操られた人の廃棄は脇の群（`Loc::PossessedTrash`）へ行き、Clean-up の後で戻る。追加ターンは今のターンの後に、Outpost のターン、Possession のターンの順で列に入る。勝利点トークンも操る人へ渡していたが、2023 年のエラッタの回で操られた人に残すように直した（下の節）。
- Harbinger の捨て札を調べる手順（`Plan::look_discard`、`Move::LookDiscard`）: 持ち主の見え方（`Vis::Owner`）なので、持ち主のターンでは何も変えず、Possession のターンでは操る人が捨て札の全部を知る。操る人はそこから選ぶので、見なければ観測から合法手が決まらない。前は、Possession のターンの Harbinger の決定で、操る人の観測の合法手が本物より少なかった（テスト `the_possessor_sees_the_discard_pile_harbinger_looks_through` は、直す前に `left: ... len: 2 ... right: ... len: 4` で落ちた）。Harbinger の `RUNS` の `plan` は 3 から 4 になった。
- 観測: Possession の脇の廃棄の札を `Zone::PossessedTrash` で読む。最後に引いた札を誰が見たか（`Own::drawn_seen`）を区画が持ち、`drawn` の欄は持ち主、持ち主のターンを操る人、その山札の位置を見ていた人に見せる。`Observation::unreached` を公開の読み取りにした。
- 自己検査と観測の検査: 王国を引くカードの集まりを選べる（`Config::pool`。`BASE_SET` は基本セットの 26 種、`KINGDOM_CARDS` は 29 種）。例は最後の引数で 26 か 29 を取り、既定は 29 である。自己検査は始まった追加ターンを数え、新しい行 `extra_turns` に出す。観測の検査は、カードの集まりに Possession があれば、3つに1つの対局と組の王国に Possession を入れ、4つ目の二つの世界の検査 `possessed_worlds` を足した。

### Possession のターンに誰が何を知るか

操る人を P0、操られた人を P1 とする。ページは、断りがなければ Dominion-Alchemy-Rules の PDF のページである。「Q-0010」の行は、ルールブックで決まらず、エンジンが仮定 A（そのターンに動いた札と、カードの効果で見た札だけ）で決めたものである。2026-12-16 にユーザーが A と答えた。

| 事実 | P0（そのターンの間） | P0（ターンの後） | P1 | 出典 | 決め方 |
|---|---|---|---|---|---|
| P1 のターンの始めの手札 | 全部見る（観測が P1 の手札を持つ） | Clean-up で捨てた札として、捨て札の見た印に残る（シャッフルまで） | 自分の札 | p.5（ターンの間ずっと札を見る） | ルールブック |
| P1 がそのターンに引く札 | 見る（引く移動の見た印が P0 にも付く） | 手札にあれば手札の印、捨てれば捨て札の印 | 自分の札 | p.5 | ルールブック |
| P1 が効果で見る札（Sentry の山札の上） | 見る | 両方が見た山札の位置として残る | 自分の札 | p.5（効果で見てよい札も見る） | ルールブック |
| Library が引いて尋ねる札（フレームの札） | 見る（`sees_as`） | 手札の印 | 自分の札 | p.5、Dominion2nd p.13 | ルールブック |
| P1 の捨て札（Harbinger で調べた時） | その時点の全部を見る | 捨て札の印（シャッフルまで） | 自分の札 | p.5、Dominion2nd p.12 | ルールブック |
| P1 の捨て札（効果で調べない時） | 前からある札は一番上と印の札だけ。そのターンに置かれた札は見る | 同じ | 自分の札 | Dominion2nd p.9（捨て札は調べない） | Q-0010 |
| P1 だけが前のターンまでに見た山札の位置 | 見ない（引けば見る） | 同じ | 自分の札 | なし | Q-0010 |
| Clean-up で引いた P1 の次の手札 | 見る | 手札の全部に印 | 自分の札 | p.3 の例、p.5 | ルールブック |
| 脇に置いた P1 の廃棄の札 | 見る（公開） | 公開 | 見る（公開） | p.5 | ルールブック |
| P1 の決定（誰が、誰のために、何の決定か） | 自分が答え、合法手を持つ | なし | 決定の種類だけ見る。合法手は持たない | Q-0012 | 仮定（Q-0012） |
| P0 自身の手札、山札、捨て札 | 自分の札 | 自分の札 | 見た印の分だけ | Dominion2nd p.9 | ルールブック |

表の各行には、観測がその事実を持つことか持たないことを確かめるテストがある。`the_possessor_sees_the_possessed_hand_and_holds_the_choices`、`sentry_in_a_possessed_turn_shows_the_possessor_the_cards_and_sets_the_trashed_one_aside`、`library_in_a_possessed_turn_shows_the_possessor_the_drawn_card`、`the_possessor_sees_the_discard_pile_harbinger_looks_through`、`the_possessor_sees_the_next_hand_drawn_in_the_clean_up`、`trashed_cards_are_set_aside_and_return_after_the_clean_up`（`engine/src/cards/alchemy/possession.rs`）、`determinize_in_a_possessed_turn_deals_every_consistent_assignment_uniformly`（`engine/src/observe.rs`）である。

### 誰が答えるか

公開の読み取りは `State::decision()`（と `State::status()`）の `Decision::actor` で、Possession のターンには操る人を返す。`subject` はルールの上で誰の決定かを言う。2つのエージェントで対局する呼び出し側は、`actor` を聞き、`observe(actor)` を渡せばよい。テスト `a_caller_asks_the_possessor_and_its_observation_holds_what_it_may_know` は、Possession のターンを公開の API だけで進め、どの決定でも、`actor` が操る人で、その観測の合法手が本物と等しく、観測が P1 の手札の全部を持つことを確かめる。`engine/examples/caller.rs` は、もともと `actor` を読む。

### 観測とサンプリング

- フレームの欄: 4枚のカードの止まる構造体のうち欄を持つものはない（Caravan の `NextTurn` は大きさ 0 の後の効果、Outpost、Possession、Potion は止まらない）。エンジンに足したのは `Step::LookDiscard { player }` だけで、欄はプレイヤーなので公開と宣言した。届かない（`unreached`）と宣言した欄で、この単位で届くようになったものはない。観測の検査は、往復ごとと二つの世界の手ごとに、`unreached` が 0 でなければ落ちる。下の実行では `failures=0` だった。
- 届かない欄の見え方: 読み取り `Observation::unreached` を公開にした。`observe` の中の assert にしなかった。準備がそうした欄に届くカードを拒む限り、0 でない値はエンジンの誤りであり、そのとき呼び出し側（まとめて進める環境）は、学習の途中で panic するより、その観測を捨てるか数える方を選べる。検査とテストは、そうした欄を手で置いた状態で数え方を確かめる（`a_frame_field_declared_unreached_is_counted_and_fails_the_round_trip`）ので、assert にするとその確かめ方を変える必要がある。
- `drawn` の宣言: 前は、見る側がその札を見ていないことを前提にしていた。見る側が持ち主のターンを操る時は、前から見せていた（`sees_as`）。見る側がその札の山札の位置を見ていた時（Possession のターンに Artisan で山札に置かれた Action を、Clean-up の後も山札に残っていれば、後で持ち主の Library が引く時）、観測は欄を隠し、`determinize` は別の Action を配るか、手札に隠れた札がなければ panic した。テスト `a_drawn_card_whose_deck_position_the_viewer_saw_is_kept` は、P1 が公開して山札に置いた Village を P1 の Library が引く対局で、直す前に `the drawn card's types match no hidden card of its owner` で panic した。今は区画が最後に引いた札を誰が見たかを持ち（`Own::drawn_seen`。引く移動の時の、その札の見た印）、観測とサンプルはその見る側に欄を見せたまま残す。誰がどの山札の位置を見たかは公開なので、この印も公開である。
- 一様さ: `small_game` を P0 が操る P1 のターンにした状態で、P1 の手札は見え、隠れた場所は P1 の捨て札の一番上の下、P0 の見ていない P1 の山札の位置と未知の部分、P0 の自分の固定された位置である。本物の状態から候補を全部作り、P0 の観測が等しいものを集め、隠れた札の並べ方の割合で確率を出した。それが観測から導いた一覧と等しく、120,000 回の `determinize` で、どの配り方も期待値から標準偏差の 5 倍以内にあり、ほかの配り方は出なかった（`cargo test --locked --lib determinize_in_a_possessed -- --nocapture` が `possessed deals: 8 allowed, 8 seen over 120000 determinizations` と表示した）。サンプルの合法手は本物と等しい。Library の引いた札の一様さのテストは、持ち主と見る側を入れ替えたものを足した（第4回のレビューの U1）。
- 二つの世界: 観測の検査の王国の3つに1つは Possession を持つ。Possession のターンでは操る人が P1 の手札と引いた札を見るので、`two_worlds` の組のうち、P1 の手札が違う組は、そのターンが始まった所で見分けられ、観測も違う（`told_apart_possessed_as_possessor`）。乱数のエージェントは Possession を遅くにしか買わないので、`possessed_worlds` を足した。欲張りなエージェントで Possession のターンまで進め、組の半分はそのターンの最初の決定で（操る人に見えない札だけが違う）、残りはその前の最後の決定で（P1 の手札も違う）、見る側の観測から2つの世界を引き、見る側は組の半分で操る人、半分で操られた人である。数は下の「確かめたこと」にある。検査の読み（`visible`、`shown_by`）は、操る人が見る P1 の手札と選んでいる途中の札、P1 が引いた札、P1 が調べた捨て札を読む。

### ログ

`GameLog` は、Possession のターンの選択を、その actor（操る人）と一緒に記録する。追加ターンは状態だけで決まるので、記録するものはない。全部の偶然の結果を持つログは、別のシードで再生しても同じ最後の状態になる（テスト `games_with_extra_turns_and_possessed_turns_replay_without_the_seed`、Possession と Outpost のある王国の 60 局。`cargo test --locked --lib games_with_extra -- --nocapture` が `replayed turns: outpost=188 possessed=33 possessor_choices=199` と表示した）。ログは前の単位と同じく対局の完全な記録で、プレイヤーには渡さない。

### 決定を返す決まり（A1）と追加ターン

「決定を1つも返さなかったターン」は、種類を問わず直前のターンである。Outpost のターンと Possession のターンも1つのターンで、Possession のターンでは操る人に返した決定がそのターンに返した決定である。返す最初の決定は、そのターンの actor が受け取る。どのターンにも Action フェイズの決定があるので、`step` は2ターン以内に戻る。コードは変えていない（`Turn::returned` と `Turn::return_first` は種類を問わずターンごとに動く）。テスト `a_turn_after_a_possessed_turn_that_returned_nothing_returns_its_first_decision` は、札のない P1 の Possession のターンが何も返さず、P1 の普通のターンの最初の決定（手は Stop だけ）が P1 に返ることを、`a_possessed_turn_after_a_turn_that_returned_nothing_returns_its_first_decision_to_the_possessor` は、何も返さなかった P0 の Outpost のターンの後、P1 の Possession のターンの最初の決定（手は Stop だけ）が操る人 P0 に返ることを、`a_turn_after_an_outpost_turn_that_returned_nothing_returns_its_first_decision` は Outpost のターンの後の P1 のターンで同じことを確かめる。前の版の1つ目のテストは P1 を2回続けて操っていたが、2023 年のエラッタの回で、その対局は規則で起きなくなったので、今の形に変えた。

### 上限

- フレームの積み: 使用の外の深い所に、ターンの始めの窓が保留効果を解決する所（Action の決定、`SetPhase`、窓、効果のフレーム）を足した。`RUNS` の新しい列 `starts` が効果のフレームの数で、Caravan は 2（引く手順と、シャッフルの窓ともう一度の引く手順）である。3 + 2 = 5 は、どの王国にもある財宝の使用の 5 と等しいので、上限を決めない。
- 保留効果: Caravan の `later` が1つ加わる。場に残すだけの項目は、どのカードが登録しても同じ値なので、プレイヤーごとに1項目で、`RUNS` の `holds`（Outpost）のある王国ではプレイヤーの数を足す。
- 固定される場の記録: 種類ごとの `pins` と山の枚数の積の和に、使用中の1枚の 1 を足す式に決め直した（容量の表の場の記録の行に導き方）。Throne Room は 2、Vassal は 1、Caravan と Outpost は 1。前の式（決定からの使用の 1 と、札を使う種類の1枚ごとに 3）では、Throne Room、Vassal、Caravan、Outpost のある王国が 81 になり、64 を超えて正しい王国を拒んだ。今の式では 51 である。
- `RUNS` の各値が上限を決めるか: テスト `each_runs_value_sets_a_bound_or_is_slack` は、表の写しで1つの値を1つ下げ、その行のカードだけの王国（基本のカードは基本の山だけ、Potion は Possession の王国）で3つの上限が変わるかを見る。積みの上限は種類ごとの項の最大と札を使う種類の段の和で、種類を足すと競う項が増え、王国全体の `fires` と `starts` が上がって窓の項も上がるだけなので、自分のカードだけの王国で上限を決めない値は、どの王国でも決めない。保留効果と固定の上限は和なので、その列はカードのある王国でいつも決める。`cargo test --locked --lib each_runs_value -- --nocapture` が出した、上限を決める値と王国は次のとおりである。
  - 積み: Bandit の `cont` 4（{Bandit} で 6）、Council Room、Festival の `plan` 3（6）、Harbinger、Market、Poacher、Sentry の `plan` 4（7）、Merchant の `fires` 1（6）、Moat の `fires` 2（7）、Outpost の `plan` 3（6）、Vassal の `plan` 3（{Vassal} で 16）。
  - 保留効果: Outpost の `holds`（{Outpost} で 2）。
  - 固定: Caravan、Outpost、Vassal の `pins` 1（11）、Throne Room の `pins` 2（21）。
  - 残る 41 の値は、どの王国でも上限を決めない。多くは、どの王国にもある財宝の使用の 5、または自分の使用の窓の項より小さい。Militia と Throne Room の `cont` 1、Caravan の `starts` 2、Library の `cont` 3、Potion と Possession の `plan` 1 もここに入る。テストは、この 41 の名前の一覧を固定している。
- 決定から使う Action が場の記録を見つけられない道（後の作業の一覧の PR 17 の項）: 準備は固定の上限が 64 を超える王国を拒むので、64 の記録が全部生きていても、固定された記録は入る札を除いて 63 以下で、どれかを数に落とせる。届かないことを、上限の式と、64 の記録が全部生きている対局で Village が場に出るテスト（`an_action_played_from_the_decision_always_finds_an_in_play_record`）で示した。コードは変えていない。

### 後の作業の一覧から閉じたもの

- `listens` を本物の聞き手で確かめる: ターンの始めを待つ Caravan の項目があれば、その時点は聞き、捨てる時と廃棄する時は聞かない（`a_waiting_caravan_listens_at_the_start_of_a_turn_only`）。
- 違うプレイヤーの項目と、どの項目を取るか: P0 と P1 の Caravan の項目があり、P0 のターンの始めの窓は P0 の項目だけを出して1つ減らし、P1 の項目は P1 のターンまで待つ（`each_start_of_turn_window_takes_its_own_player_s_entry`、`the_start_of_turn_draw_is_required_and_offered_to_its_owner_only`）。
- 2回の使用の `keeps`: Throne Room で使った Caravan（Throne Room も残る。`throne_room_on_caravan_stays_with_it_and_draws_two_next_turn`）と、Throne Room で使った Throne Room が使った Caravan（内側の Throne Room だけが残る。PR 21 のレビューの後で直し、テストを `of_two_throne_rooms_only_the_one_that_played_the_caravan_stays` に改めた）。

### 確かめたこと（この単位）

数は、書き添えたコマンドの出力である。release の例は、HEAD 1da54f1 でビルドした写しで1回動かし、`Step::ExtraTurn` の確認を足した HEAD cd1a880 でビルドした写しでもう1回動かした。2回の出力は、時間の行のほかは `diff` で全部同じだった（自己検査の3つのコマンドと観測の検査）。自己検査の3つのコマンドは、追加ターンの列の長さを測るようにした HEAD 058fe1a でもう1回動かし、時間の行と `extra_turns` の行のほかは cd1a880 と同じだった。測る欄は測る `Steps` にだけあり、観測の検査は使わない。下の行はその出力である。共有のマシンで、058fe1a の自己検査の前後の 1 分の load average は 3.23 と 4.03 だった（`sysctl -n vm.loadavg`）。

- 自己検査（29 種）: `selfcheck 100000 2000 20261216 1000` は終了コード 0 で、`selfcheck agent=Uniform games=100000 steps=51545550 decisions=39473587 turns=11960850 capped=0 panics=0 census_failures=0 invariant_failures=0` と `selfcheck agent=Greedy games=100000 steps=39165308 decisions=27408954 turns=7308509 capped=0 panics=0 census_failures=0 invariant_failures=0`、`replay games=2000 replays_equal=2000 copies_independent=2000` を出した。
  - 新しいカードの使用（Uniform、Greedy の順）: Caravan 126,800 と 339,986、Outpost 29,516 と 148,737、Possession 158 と 29,372、Potion 197,157 と 554,774（出力の `plays` の行）。
  - 追加ターン: `extra_turns outpost=28784 possessed=154 queue_max=1`（Uniform）と `extra_turns outpost=137794 possessed=28945 queue_max=2`（Greedy）。`queue_max` は、待っている追加ターンの列の最長で、容量は 4、容量の表の型の調べの最長は 3 である。
  - 決定の種類: Uniform の `decision_kinds` の行は 26 の名前を持ち、origin/main の同じ行（シード 20261216）にない名前は、ターンの始めの窓 `Start/1`（Uniform 62,338、Greedy 163,889）だけである。新しいカードは自分では決定を尋ねない。
  - 測った最大と導いた上限: `maxima stack=9 stack_bound=27 in_play_records=13 pinned_records=6 pinned_bound=51 pending=4 pending_bound=6 deck=92 cards_in_game=286`（Uniform）と `maxima stack=10 stack_bound=27 in_play_records=28 pinned_records=11 pinned_bound=51 pending=4 pending_bound=6 deck=103 cards_in_game=286`（Greedy）。`stack_bound`、`pinned_bound`、`pending_bound` は、その実行の王国の上限の最大である。1局の札の総数の最大は 286（基本の山 150、Potion 16、初期の山札 20、王国の山 100）で、`DECK_CAP`（今は 1024）より小さい。
- 基本セットの対局は変わらない: 同じ写しで `selfcheck 100000 2000 20261216 1000 26` と `selfcheck 50000 1000 4242 1000 26` を実行し、origin/main（306fd6a）でビルドした例の同じコマンドの出力と `diff` で比べた（時間の行と新しい `extra_turns` の行を除く）。違ったのは `maxima` の行だけで、2つずつだった（新しい `extra_turns` の行は、どちらも `outpost=0 possessed=0 queue_max=0`）。`pinned_bound` は 61 から 31 になった（上限の式を決め直した）。シード 20261216 の Uniform では、測ったスタックの最大が 9 から 10 になった（Harbinger の計画に、捨て札を調べる手順が1つ加わった）。`steps`、`decisions`、`turns`、`plays`、`decision_kinds`、`results`、`replay` の行は全部同じだった。
- 観測の検査（29 種）: `obscheck 3000 5 60000 20261216 1000` は終了コード 0 で、`obscheck agent=Uniform games=3000 capped=0 steps=1546232 round_trips=3098464 at_own_decision=1546232 failures=0 panics=0`、`obscheck agent=Greedy games=3000 capped=0 steps=1181756 round_trips=2369512 at_own_decision=1181756 failures=0 panics=0`、`playouts from determinized states=15000 steps=6837816 capped=0` と `=14976 steps=7258707 capped=0`、両方で `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000` を出した。二つの世界は次のとおりで、どれも `equal` が `compared` と等しく、`counters_differ=0` である。
  - `two_worlds pairs=60000 ... compared=8347741 equal=8347741 told_apart=58451 observations_differ=53107 forgotten=5344`、Possession のターンの中で比べた手は `compared_possessed_as_possessor=111`、そのターンで見分けられた組は `told_apart_possessed_as_possessor=637`（操られた人の手札が違う組）。
  - `sampled_worlds pairs=59900 ... compared=6024859 equal=6024859 told_apart=57975 observations_differ=51797 forgotten=6178`、`compared_possessed_as_possessor=57 compared_possessed_as_possessed=177`。
  - `hand_worlds pairs=59903 ... compared=5359566 equal=5359566 told_apart=57980 observations_differ=52484 forgotten=5496`、`compared_possessed_as_possessor=12 compared_possessed_as_possessed=277`。
  - `possessed_worlds pairs=17323 differ_at_start=15641 ... compared=240941 equal=240941 told_apart=16993 observations_differ=16217 forgotten=776`、`compared_possessed_as_possessor=14973 compared_possessed_as_possessed=54894 compared_outpost=2201 told_apart_possessed_as_possessor=6663 told_apart_possessed_as_possessed=1044`。60,000 組のうち、欲張りなエージェントが 400 ターン以内に Possession のターンに届いた組だけを数える。
  - 新しいカードの比べた使用（見る側 / 相手、`plays_viewer/other` の行）: `two_worlds` で Caravan 17748/1669、Outpost 6521/115、Possession 655/0、Potion 2054/3017。`possessed_worlds` で Caravan 986/497、Outpost 471/230、Possession 177/215。
- 植えた誤り: この単位が足した行と、名指しされた道に、28 の誤りを1つずつ写しに植え、`cargo test --locked --lib` を1回ずつ実行した（未追跡の `scratch/plants.py`。写しは `engine/` を複写し、元の木は変えない）。どのテストも落ちなかった時だけ、release の `obscheck 200 2 1000 31415926 1000` と `selfcheck 500 50 1 1000` も動かした。最初の回で4つ（P16、P18、P21、P24）がどのテストも落とさなかった。P16 と P18 にはテストを足し、P21 はエンジンを直した（`Step::ExtraTurn` が引数のプレイヤーを読まず、Possession が自分を操るように書いても何も変わらなかった。今は、列が使うプレイヤーと違えば止まる）。足した後、その4つをもう一度植えた。落ちたテストの数と、その1つの名前を書く。
  - P01 操る人に操られた人の手札を見せない: 12（`the_possessor_sees_the_possessed_hand_and_holds_the_choices`）
  - P02 操られた人の廃棄の札を戻さない: 2（`trashed_cards_are_set_aside_and_return_after_the_clean_up`）
  - P03 獲得を操られた人に残す: 5（`a_card_bought_in_the_possessed_turn_goes_to_the_possessor`）
  - P04 同じプレイヤーのターンの後の Outpost に追加ターンを与える: 2（`outpost_in_the_turn_after_its_player_s_own_turn_does_nothing`）。2023 年のエラッタの回で、このテストは手札が3枚になることも確かめる `outpost_in_the_turn_after_its_player_s_own_turn_gives_no_turn_but_a_hand_of_three` に変えた。
  - P05 最初の Clean-up で Caravan を捨てる（Clean-up がホストを読まない）: 13（`caravan_stays_in_play_until_the_clean_up_of_the_turn_it_draws_in`）
  - P06 Caravan が残るのに Throne Room を捨てる（Throne Room を `keeps` に登録しない）: 5（`throne_room_on_caravan_stays_with_it_and_draws_two_next_turn`）
  - P07 Library の引いた札を全員に見せる（新しい `drawn` の判定を常に真に）: 10（`obscheck_runs_clean_for_both_agents`）
  - P08 Possession のターンに、操る人の観測とサンプルの捨て札を本物で埋める: 2（`determinize_in_a_possessed_turn_deals_every_consistent_assignment_uniformly`）
  - P09 Harbinger が捨て札を調べない: 4（`the_possessor_sees_the_discard_pile_harbinger_looks_through`）
  - P10 捨て札を調べても操る人に印を付けない: 4（同じテスト）
  - P11 最後に引いた札を誰が見たかを記録しない: 1（`a_drawn_card_whose_deck_position_the_viewer_saw_is_kept`）
  - P12 Potion のコストがあっても Potion の山を置かない: 10（`possession_is_bought_with_six_coins_and_a_potion`）
  - P13 Potion の山を 10 枚にする: 2（`the_potion_pile_is_in_the_supply_only_with_a_potion_cost`）
  - P14 保留効果の上限に場に残すだけの項目を数えない: 4（`merchant_needs_one_pending_entry_per_player`）
  - P15 Throne Room の `pins` を 1 にする: 2（`each_copy_pins_the_records_of_its_row`）
  - P16 ターンの始めの項 `START` を 2 にする: 最初の回は 0。足したテストで 1（`caravan_s_draw_at_the_start_of_a_turn_reaches_the_start_term`）
  - P17 Caravan の `starts` を外す: 1（`each_runs_value_sets_a_bound_or_is_slack`）
  - P18 そのターンの Outpost を全部働かせる: 最初の回は 0。足したテストで 1（`of_two_outposts_in_one_turn_only_the_first_stays`）
  - P19 Possession のターンを Outpost のターンより先に列に入れる: 2（`possession_and_outpost_in_one_turn_take_the_outpost_turn_first`）。2023 年のエラッタの回で列の取り方が変わった後は、どのテストも落ちない、同じ値になる植えである（レビュー A の再植え。下の「PR 21 のレビューの後で直したこと」）。
  - P20 追加ターンを同点の判定に数える: 9（`the_possessed_turn_does_not_count_for_the_tie_breaker`）
  - P21 Possession が自分のプレイヤーを操るように書く: 最初の回は 0。エンジンを直した後は 35（`a_caller_asks_the_possessor_and_its_observation_holds_what_it_may_know`）
  - P22 Possession のターンの actor を subject にする: 12（`a_caller_asks_the_possessor_and_its_observation_holds_what_it_may_know`）
  - P23 検査の読みが、操る人に見える相手の手札を読まない（検査への植え）: 4（`two_worlds_the_viewer_cannot_tell_apart_observe_the_same`）
  - P24 場に残すだけの項目をターンの始めの窓に出す: 0。例も終了コード 0。同じ値になる植えである。ターンを始める時、窓を開く前にそのプレイヤーの場に残すだけの項目を消すので、持ち主の窓にその項目があることはない（`start_turn`）。窓の候補からの除外は、この順序と重なる。
  - P25 Outpost が場に残すだけの項目を登録しない: 7（`outpost_stays_in_play_until_the_clean_up_of_the_extra_turn`）
  - P26 勝利点トークンを操られた人に残す: 1（`victory_tokens_of_a_possessed_turn_go_to_the_possessor`）。2023 年のエラッタの回で、これが今の規則になった。テストは `victory_tokens_of_a_possessed_turn_stay_with_the_possessed_player` に変えた。
  - P27 Possession のターンを操られた人が決める: 18（`a_card_bought_in_the_possessed_turn_goes_to_the_possessor`）
  - P28 検査の読みが、Possession のターンに引いた札を読まない（検査への植え）: 1（`worlds_around_a_possessed_turn_observe_the_same_until_told_apart`）
- 検査、書式、テスト: `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は終了コード 0。`cargo test --locked` は `test result: ok. 341 passed; 0 failed` と文書テストの `test result: ok. 2 passed; 0 failed` を出した（origin/main は 276 と 2）。`./check_mutations.sh` は `mutations: 34 of 34 rejected for the stated reason` と `unit tests: 340 passed` を出した（足した変異は、エンジンのフレームの照合から `Step::LookDiscard` を外すもの。その時の木はテストが1つ少なかった）。
- 大きさ: `cargo test --locked --lib -- --nocapture print_sizes` は `State 5738`、`Own 894`、`Observation 5870` を出したと、この回は書いた。PR 21 のレビュー A と、レビューの後の回の同じコマンドは `State 5734`、`Own 894`、`Observation 5866` を出した（`State` は origin/main と同じ。下の「サイズの測り方」）。
- 速さ（暫定）: 共有のマシン（Apple M4 Max）で `./speed 10000 10000000 1000000` を HEAD cd1a880 でビルドした写しで1回実行した。前後の 1 分の load average は 2.07 と 1.98（`sysctl -n vm.loadavg`）。`preliminary games=10000 decisions=3609448 seconds=5.859 games_per_second=1707 decisions_per_second=616026`、`ns_per_copy=86.0`（5,738 バイト）、`ns_per_observation=467.9`、`ns_per_determinization=604.1` を出した。決定の数は前の単位の行（3,609,448）と同じなので、同じ5種の王国の同じ対局を進めた。1回の測定で、ほかの測定とは比べていない。




### 決めたこと

- 働いた Outpost は追加ターンの Clean-up まで残る（Seaside2nd の PDF 3 ページ目の Duration の決まりの読み、Q-0016）。
- Possession の脇の廃棄の札は、種類の番号の順に捨て札に戻し、最後の札が一番上になる（Q-0015）。
- Possession のターンに操る人が知るものは、上の表の Q-0010 の行のとおり仮定 A のまま（2026-12-16 にユーザーが A と答えた）。Harbinger の捨て札を調べることは、カードの効果で見てよい札として操る人に見せる（Dominion-Alchemy-Rules の PDF 5 ページ目）。
- Throne Room が使った Throne Room が Duration を使うと、Duration を直接使った内側の Throne Room だけが残り、外側の Throne Room は使ったターンの Clean-up で捨てる（Seaside2nd の PDF 3 ページ目、ユーザーが提供した 2019 年の規則の変更を集めたページ）。この回は2枚とも残すと推論していたが、PR 21 のレビュー B の指摘で直した。
- 観測の検査は Possession を3つに1つの王国に入れる。自己検査の王国は、引く集まりから一様に選ぶまま変えない。

### 次の単位へ

- まとめて進める環境の単位: 席を選ぶのは `Decision::actor` で、`subject` ではない。Possession のターンには、操る人のエージェントが操られた人の決定に答え、その観測（操る人の `observe`）を受け取る。観測を数値にする時、`Zone::PossessedTrash` と、操る人に見える相手の手札を落とさない。`Observation::unreached` が 0 でない観測は捨てるか数える。
- Reserve と「別の札として使う」群: 窓が選んだ源（`Fire` の `Source::Card`）、`PlaySupply`、`Inherit` は、まだ届かない欄である（Ratcatcher の単位で、酒場の源の決定がこの欄に届かないことを確かめた。`Step::Call` は消した）。Royal Carriage の `keeps` は、場の記録の式に足す。Band of Misfits が Supply の Caravan を使う場合は、2025 年 2 月のエラッタのページによれば現行の文面では起きない（持続カードを使えない）ので、そのホストと `pins` は足さない。旧い文面（Dark Ages のルールブック 2020 年版）を採ることになった時だけ足す。Band of Misfits の `pins` は単位 2 で 1 にした（下の「Band of Misfits の単位」）。
- Nocturne の群: Boon と The River's Gift の保留効果、`KEEP_UNTIL_CLEANUP` は保留効果の上限に足す。Night フェイズのある Possession のターンは、操る人が Night の決定にも答える。
- 速さの単位: 下の暫定の値を参照。`Own::drawn_seen` で `Own` は 2 バイト増えたが、`ExtraTurns` が 4 バイト減り、`State` は origin/main と同じ 5,734 バイトである（PR 21 のレビューの後の回の `print_sizes`）。

## Possession と Outpost の 2023 年のエラッタの回

ブランチ `m1/probe-turns` の続きで、Possession をルールブックの版から今の規則に合わせた。手元の Alchemy のルールブックは 2023 年のエラッタより前の版である。今の規則の出典は、ユーザーが 2026-12-16 に貼った日本語のドミニオン wiki の Possession のページ（2026-11-14 の版。以下「wiki のページ」。リポジトリには入れず、写さない）である。項目ごとの今の規則、出典、テストは [docs/rules/cards/alchemy.md](../rules/cards/alchemy.md) の「Possession の今の規則」にある。この回の前に、origin/main（PR 20 の3つのファイル）をブランチに merge した。`engine/src/` と `python/` には衝突がなかった。

### wiki のページが変えたもの

- 1ターンに何回使っても、Possession のターンは1つ。`ThisTurn::possessed` を数から真偽にした。テスト `two_possessions_in_one_turn_give_one_possessed_turn`、`throne_room_on_possession_gives_one_possessed_turn`。
- 操られた人の2回続けての追加ターンになる Possession のターンは行わない。`ExtraTurns::take` が、直前のターンが同じ人の追加ターンなら先頭の Possession のターンを外して次に進む。外した数は自己検査の `extra_turns` の行の `possessed_not_taken` に出る。テスト `a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken`。「続けて」をターンが行われる順で数える読み（間に相手のターンがあれば切れる）は Q-0017 にし、テスト `a_possessed_turn_after_the_other_player_s_turn_is_taken_after_an_outpost_turn`、`possessed_turns_of_the_two_players_may_follow_each_other` で固定した。この制限があれば、同じターンに得た2つ目の Possession のターンは1つ目の直後に来て必ず外れる。列に容量がなければ、1ターンに1つの決まりと、回数を足して制限で外す決まりは同じ対局になる（レビュー A の型で、列を 16 にした時に違いが 0）。エンジンの列は 4 項目なので、回数を足す決まりでは、外れる Possession のターンが列を埋め、行えるターンを落とすことがある（下の植えと、PR 21 のレビューの後で直したこと）。
- 勝利点トークンは操られた人に残る。Debt だけが操る人に行く（ルールブックの PDF 5 ページ目も同じことを書いていて、前の版はこれを読み違えていた）。`Counter::VpTokens` は受け取る人に入れる。Debt を受け入れるカードはまだないので、`pay` に、その単位が操る人に回すべき所の印を書いた。テスト `victory_tokens_of_a_possessed_turn_stay_with_the_possessed_player`、`victory_tokens_got_in_a_possessed_turn_count_for_the_possessed_player_at_the_end`。
- 操る人に回した獲得は、頼んだ効果には「何も動かなかった」と返す。受け入れるカードには獲得した札を読むものがない。テスト `a_gain_redirected_to_the_possessor_tells_the_effect_its_player_gained_nothing`。獲得先がふだんの獲得先になることは、受け入れるカードでは前と同じ（どれも捨て札）。基本セットで獲得するカード（Mine、Artisan、Bureaucrat、Bandit、Workshop、Remodel、Witch の Curse、買うこと）を、Possession のターンで1つずつ確かめた。
- 廃棄した札をいったん廃棄置き場に入れてから脇に置くこと、脇の札を戻すことが捨てる動作でないこと、ターンの終わりの他の効果との順: エンジンは前から、廃棄の移動の中で脇に置き、その後で廃棄の窓を開き、戻す時に捨てる時の窓を開かない。受け入れるカードには、廃棄置き場の札を動かすものも、ターンの終わりに働くものも、捨てる時に働くものもないので、どれも結果が変わらない。`zones.rs` の `trash_for` と `turn.rs` の `end_turn` に、そうしたカードを受け入れる時の印を書いた。
- 変わらなかったもの: 操る人が決め、見ること（Q-0010 は選択肢 A と回答があり、エンジンは前から A）、Attack が操る人に当たること、ゲームの終わりの判定（テスト `no_possessed_turn_follows_the_turn_that_ends_the_game` を足した）、同点の判定（下）。

### Outpost の 2023 年のエラッタ

この回の途中で、ユーザーが2つ目のページ、日本語のドミニオン wiki の追加ターンに関する 2023 年のエラッタのページ（2025-03-04 の版。以下「エラッタのページ」。リポジトリには入れず、写さない）を提供した。Outpost も 2023 年 9 月のエラッタで変わり、Seaside2nd（2022 年）はその前の版である。現行版だけを実装する（ADR 0006）ので、Outpost もエラッタのページに従う。カードの規則は [docs/rules/cards/seaside.md](../rules/cards/seaside.md) にある。

- 前（Seaside2nd の PDF 5 ページ目）: そのターンに初めて使った Outpost で、前のターンが自分のものでない時だけ、次の手札を3枚にし、追加ターンを与えた。
- 今: 使えばいつも次の手札を3枚にし、追加ターンを予約する。その追加ターンが自分の3回続けてのターンになる時は行わない。判定は取る時に行う（`ExtraTurns::take` が、直前のターンとその前のターンが同じ人のものなら Outpost のターンを外す。`Turn::previous_was_mine` を使う）。
- エンジン: `outpost.rs` は `cleanup_draw(3)` と `extra_turn` をいつも書く。場に残す項目は、そのターンの最初の Outpost で前のターンが自分のものでない時だけ書く。型のテスト `an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s` は、2人戦で Outpost と Possession だけなら、Outpost のターンが行われるのはちょうどその時で、しかも使ったターンのすぐ次であることを示す。そのため、場に残る Outpost と、行われる追加ターンが食い違わない（`cargo test --locked --lib an_outpost_turn -- --nocapture` が `outpost model: taken=178 refused=108 after_own_extra_turn=80 in_a_possessed_turn=118` と表示した）。
- テスト: `outpost_in_the_turn_after_its_player_s_own_turn_gives_no_turn_but_a_hand_of_three`（自分の Outpost のターンで使った Outpost）、`outpost_in_the_turn_after_a_possessed_turn_gives_no_turn_but_a_hand_of_three`（自分の Possession のターンの直後）、`of_two_outposts_in_one_turn_only_the_first_stays` と `a_second_outpost_play_in_one_turn_does_nothing_more`（1ターンに2回）、`outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own`（操られたターンの中）。前の2つは、前の版では5枚の手札を確かめていた。
- Possession のページの脚注は、Outpost も追加ターンが続く時は得られないとまとめている。操られたターンで使った Outpost（上の行の 118 の場合）だけで答えが違い、エンジンはエラッタのページと Dominion-Alchemy-Rules の PDF 5 ページ目に従う。

### 待っている追加ターンの順（Q-0011）

ユーザーの回答は、全部を予約された順に行う、である。2つのページの決まりは、直前のターンのプレイヤーの追加ターンから行い、1人に複数あればその人が選ぶ、である。エラッタのページのコメント欄の例（同じ人に Possession のターンと Outpost のターンが待つ）も、制限を取る時にターンの順で数え、選ぶ順で行えるターンが変わるとしていて、エンジンの読み（Q-0017 の選択肢 A を含む）と合う。

- 型: 2人、各ターンに Outpost を 0 回から 2 回、Possession を使うか使わないか。エンジンの `ExtraTurns`（直前のターンのプレイヤーの項目を予約された順に取る）と、ページの決まり（そのプレイヤーの選び方を全部たどり、Outpost は使った回数だけ予約する）を同じ手で並べて進め、たどり着く組を幅優先で全部たどる（組は有限）。各組で、ページの決まりの各選び方が取るターンと、エンジンが取るターンを比べた。`cd engine && cargo test --locked --lib the_queue_takes -- --nocapture` が `extra turn model: joint_points=331 page_choices=347 outpost_not_taken=136 possessed_not_taken=24 longest_queue=3` と表示した。どの組のどの選び方でも等しかった。選び方が2つ以上ある組はあるが、行えないターンを先に外すか後で外すかの違いになる。列の最長は 3 項目で、容量の 4 に届かない。
- 予約された順（回答）とは違う。最小の例は、P0 が Outpost と Possession を使い、Outpost のターンでもう一度 Outpost を使った後である。ページの決まりでは P0 の2つ目の Outpost のターンが先に来て3回続けてのターンとして外れ、P1 の Possession のターン、P1 の普通のターンと続く。予約された順では P1 の Possession のターンの後に P0 の Outpost のターンを行う。テスト `an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn` がエンジンの順を固定する。分かれる場合の数は、この回の作業者の未追跡の下書きの型で数えたもので、リポジトリから動かし直せないので、PR 21 のレビューの後の回で数を外した。
- 2つが違うので、ページの決まりを実装し、最小の例を Q-0011 に書いた。どちらに従うかはユーザーに確かめる。

### 同点の判定

Dominion2nd の PDF 6 ページ目は、同点ならターンの少ない方が勝つと書き、追加ターンには触れない。Seaside2nd の PDF 5 ページ目（Outpost の項）と Dominion-Alchemy-Rules の PDF 6 ページ目は、追加ターンを数えないと書く。wiki のページのコメント欄の回答も、追加ターンは経過したターンの数に入らないとする。エンジンは前から通常のターンだけを数える（テスト `the_possessed_turn_does_not_count_for_the_tie_breaker`）。

### 確かめたこと（この回）

数は、書き添えたコマンドの1回の実行の出力である。release の例は、HEAD 0132523（エンジンの最後の変更。その後はコメントと文書だけ）でビルドした写しで動かした。共有のマシンで、自己検査の前の 1 分の load average は 12.89 だった（`sysctl -n vm.loadavg`）。

- 型のテスト: `cd engine && cargo test --locked --lib -- the_queue_takes an_outpost_turn --nocapture` が `extra turn model: joint_points=331 page_choices=347 outpost_not_taken=136 possessed_not_taken=24 longest_queue=3` と `outpost model: taken=178 refused=108 after_own_extra_turn=80 in_a_possessed_turn=118` を出した。
- 自己検査（29 種）: `selfcheck 100000 2000 20261216 1000` は終了コード 0 で、`selfcheck agent=Uniform games=100000 steps=51544991 decisions=39473030 turns=11960776 capped=0 panics=0 census_failures=0 invariant_failures=0`、`selfcheck agent=Greedy games=100000 steps=39163882 decisions=27405390 turns=7308915 capped=0 panics=0 census_failures=0 invariant_failures=0`、`replay games=2000 replays_equal=2000 copies_independent=2000` を出した。
  - 追加ターン: `extra_turns outpost=28753 possessed=155 queue_max=1 outpost_not_taken=183 possessed_not_taken=0`（Uniform）と `extra_turns outpost=137218 possessed=28638 queue_max=2 outpost_not_taken=7184 possessed_not_taken=2`（Greedy）。外れた Outpost のターンは、自分の Outpost のターンで使った Outpost のものがほとんどと読める（数えていない）。
  - 使用（Uniform、Greedy の順、`plays` の行）: Caravan 126,801 と 339,980、Outpost 29,482 と 148,095、Possession 160 と 29,327、Potion 197,155 と 554,404。
  - 最大と上限: `maxima stack=9 stack_bound=27 in_play_records=13 pinned_records=6 pinned_bound=51 pending=4 pending_bound=6 deck=92 cards_in_game=286`（Uniform）、`maxima stack=10 stack_bound=27 in_play_records=28 pinned_records=11 pinned_bound=51 pending=4 pending_bound=6 deck=106 cards_in_game=286`（Greedy）。追加ターンの列は最大 2 で、型の最長 3 と容量 4 の内にある。保留効果と固定の上限は、この回で変わらない。
- 基本セットの対局は変わらない: `selfcheck 100000 2000 20261216 1000 26` と `selfcheck 50000 1000 4242 1000 26` を、この回の写しと、前の頭 ce08fc5 の写し（`git archive` で取り出してビルドした）で動かし、`seconds` の行を除いて `diff` で比べた。違いは、どちらのシードでも `extra_turns` の行に2つの欄（`outpost_not_taken=0 possessed_not_taken=0`）が加わったことだけで、`selfcheck`、`plays`、`decision_kinds`、`results`、`maxima`、`replay` の行は同じだった。4つとも終了コード 0。
- 観測の検査（29 種）: `obscheck 3000 5 60000 20261216 1000` は終了コード 0 で、`obscheck agent=Uniform games=3000 capped=0 steps=1546041 round_trips=3098082 at_own_decision=1546041 failures=0 panics=0`、`obscheck agent=Greedy games=3000 capped=0 steps=1182990 round_trips=2371980 at_own_decision=1182990 failures=0 panics=0`、両方で `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000` を出した。4つの二つの世界の検査は、どれも `equal` が `compared` と等しく `counters_differ=0` だった。
  - `two_worlds pairs=60000 ... compared=8346419 equal=8346419`、Possession のターンの中で比べた手は `compared_possessed_as_possessor=111 compared_possessed_as_possessed=0`、Outpost のターンの中は `compared_outpost=37864`。
  - `sampled_worlds pairs=59900 ... compared=6024079 equal=6024079`、`compared_possessed_as_possessor=57 compared_possessed_as_possessed=177`。
  - `hand_worlds pairs=59902 ... compared=5358734 equal=5358734`、`compared_possessed_as_possessor=12 compared_possessed_as_possessed=269`。
  - `possessed_worlds pairs=17321 ... compared=239642 equal=239642`、`compared_possessed_as_possessor=15047 compared_possessed_as_possessed=54417 compared_outpost=2135 told_apart_possessed_as_possessor=6631 told_apart_possessed_as_possessed=1047`。
  - 新しいカードの比べた使用（見る側 / 相手、`plays_viewer/other` の行）: `two_worlds` で Caravan 17760/1672、Outpost 6471/116、Possession 657/0、Potion 2054/3019。`possessed_worlds` で Caravan 984/496、Outpost 474/217、Possession 176/212。
- 植えた誤り: 変えた項目ごとに古い振る舞いを写しに植え、`cargo test --locked --lib` を1回ずつ動かした（未追跡の `scratch/plants.py`）。落ちたテストの数と名前。
  - 回数を足し、制限もない（Possession の前の規則）: 6（`two_possessions_in_one_turn_give_one_possessed_turn`、`throne_room_on_possession_gives_one_possessed_turn`、`a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken` ほか）。
  - 回数を足すだけ（制限は残す）: 0。この回は同じ対局になると書いたが、誤りだった。レビュー A の3ターンの対局（P0 が Outpost と Possession を2回、P0 の Outpost のターンに Possession を2回、P1 の Possession のターンに P1 が Outpost と Possession を2回）では、4 項目の列が外れる Possession のターンで埋まり、P1 の Outpost のターンが落ちる。PR 21 のレビューの後の回で、この対局をテスト `possessions_played_twice_in_three_turns_drop_no_turn` にした。
  - Possession の制限を外す: 4（`a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken`、`the_queue_leaves_untaken_the_turns_the_errata_do_not_allow` ほか）。
  - 制限を、プレイヤーを問わない2回続けての追加ターンにする: 8（`possession_in_a_possessed_turn_possesses_the_possessor` ほか）。
  - 制限を Q-0017 の選択肢 B（そのプレイヤー自身の前のターン）にする: 5（`a_possessed_turn_after_the_other_player_s_turn_is_taken_after_an_outpost_turn`、`possessed_turns_of_the_two_players_may_follow_each_other` ほか）。
  - 勝利点トークンを操る人に渡す: 2（`victory_tokens_of_a_possessed_turn_stay_with_the_possessed_player`、`victory_tokens_got_in_a_possessed_turn_count_for_the_possessed_player_at_the_end`）。
  - 獲得を頼んだ効果に操る人の獲得を返す: 1（`a_gain_redirected_to_the_possessor_tells_the_effect_its_player_gained_nothing`）。
  - 操る人の獲得を効果が指す場所に置く: 4（Mine、Bureaucrat、Artisan のテストほか）。
  - Outpost を Seaside2nd の版に戻す（3枚と追加ターンを条件が合う時だけ）: 2（`outpost_in_the_turn_after_its_player_s_own_turn_gives_no_turn_but_a_hand_of_three`、`outpost_in_the_turn_after_a_possessed_turn_gives_no_turn_but_a_hand_of_three`）。
  - 取る時の Outpost の制限を外す: 6（`an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn` ほか）。
  - 待っている追加ターンを全部予約された順に取る（Q-0011 の回答）: 4（`an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`、`the_queue_leaves_untaken_the_turns_the_errata_do_not_allow` ほか）。
  - 往復の検査で、サンプルの `drawn` の欄の確かめの結果を捨てる、または P1 の時だけ確かめる（第4回のレビューの C6、C1a）: どちらも 1（`the_round_trip_fails_a_sample_whose_drawn_field_is_wrong_for_either_viewer`）。
- 検査、書式、テスト（HEAD 5192f7c、エンジンは最後と同じ）: `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は終了コード 0。`cargo test --locked` は `test result: ok. 356 passed; 0 failed` と文書テストの `test result: ok. 2 passed; 0 failed` を出した（前の頭 ce08fc5 は 341 と 2）。`./check_mutations.sh` は `mutations: 34 of 34 rejected for the stated reason` と `unit tests: 356 passed` を出した。
- CI: 手元の `bash ci/run.sh`（shellcheck は uvx）は HEAD 5192f7c で `=== summary: 5 check(s), 0 failed` を出し、191 秒で終了コード 0 だった。GitHub の `gh pr checks 21` は 5192f7c で `ci pass 5m8s`（run 49848950917）だった。この回で CI に足したのは単体テスト 15 で、型のテストは 0.01 秒で終わる。
- 写していないことの確かめ: 足した行とコミットの文を、2つのページと3冊のルールブックの文字起こしと比べた（未追跡の `scratch/overlap.py`、英語の 6 語、日本語の 12 文字の並び）。日本語の並びは 0。英語の並びは3つで、2つのページを指す決まった呼び名の2つと、前からあるテストの名前 `possession_is_discarded_in_the_clean_up_of_its_own_turn` である。

## PR 21 のレビューの後で直したこと

PR 21 の2つのレビュー（A は仕組みと観測、B は規則）の求めに応じた回である。どちらも、基本セットの対局が変わらないこと、ターンの並びが独立に作った型と合うこと、どの上限も正しい王国で超えないことを確かめた。直したのは、規則の誤り1つ（何が場に残るか）、どのテストも捕まえない漏れの種類1つ（私的に見る手順を公開の手順で書くこと）、誤った文と出典のない文である。数は、書き添えたコマンドの1回の実行の出力である。

### 場に残る札

- 規則: Duration を直接使った札だけが、その Duration と一緒に残る（Seaside2nd の PDF 3 ページ目、ユーザーが提供した 2019 年の規則の変更を集めたページの、場に出さずに使った持続カードの節。[cards/seaside.md](../rules/cards/seaside.md) の共通の決まり）。前の `Zones::staying` は `keeps` を不動点までたどったので、Throne Room が使った Throne Room が Duration を使うと、外側の Throne Room も残った。
- 表し方: `keeps` は「この札を直接使った札」のままにし、Clean-up はホストから1段だけたどる（ホストと、ホストの `keeps`）。この回のレビューの前の版は、次の群（今の文面の Band of Misfits と Way of the Mouse）が場に出さない Duration の効果を代わりに持つと書き、保留効果の項目に印を足す計画を立てていた。これは誤りだった（第2回のレビューの求め 1）。2025 年 2 月のエラッタのページの表では、Band of Misfits、Overlord、Inheritance、Way of the Mouse が選べるのは持続でないカードだけで、Necromancer と Captain は前から持続でないカードだけを使う。ここまでに読んだページでは、場に出さずに持続カードを使う札は今はなく、保留効果のホストはいつもその持続カード自身である。そのため、1段の決まりに印は要らず、保留効果の項目はそのままでよい（ページから読んだことで、29 枚の外の札は作っていない）。次の群が扱うのは、2025 年のルール（持続カードか、それを再使用した札がターンの終わりに場にないと、その分の使用時効果を失う）である。
- B の3つの場合を、直す前に落ちるテストにした（コミット 7bac17d）。`cargo test --locked --lib -- throne_room_on_throne_room of_two_throne_rooms staying_takes throne_room_on_caravan_stays a_second_outpost_play` は、直す前に `test result: FAILED. 4 passed; 4 failed` を出し、`left: [2, 1, 0] right: [1, 1, 0]`（Caravan と Village）、`left: [2, 2] right: [1, 2]`（2枚の Caravan）、`left: [2, 1] right: [1, 1]`（Outpost と Village）と、区画のテストの `left: 7 right: 6` で落ちた。直した後（コミット 85d62ab）、同じ名前に `row_cleanup` を足したコマンドは `test result: ok. 9 passed` を出した（Throne Room と Caravan、Throne Room と Outpost、Throne Room で Throne Room を使った Village と Smithy の3つのテストを含む。どれも前と同じ振る舞い）。「どちらも残る」を固定していた2つのテストは、名前と確かめる値を直した（`of_two_throne_rooms_only_the_one_that_played_the_caravan_stays`、`staying_takes_the_hosts_and_the_cards_that_played_them_directly`）。
- 不動点に戻す植え: `Zones::staying` を前の不動点に戻すと、`cargo test --locked --lib` は `test result: FAILED. 370 passed; 4 failed` を出し、`of_two_throne_rooms_only_the_one_that_played_the_caravan_stays`、`throne_room_on_throne_room_on_two_caravans_keeps_the_inner_one_with_both`、`throne_room_on_throne_room_on_outpost_keeps_the_inner_one_only`、`staying_takes_the_hosts_and_the_cards_that_played_them_directly` が落ちた（未追跡の `scratch/plants.py` の `staying_fixed_point`）。
- 固定の上限: 動かない。上限の式は、ターンの間に1つの Throne Room の木が固定する記録を数える。ターンの間の振る舞いは変わらず、Clean-up の後に残る記録が減るだけなので、測る最大は増えず、導いた値も同じである（`each_copy_pins_the_records_of_its_row` など、上限のテストは全部の実行で通った）。

### 文の直し

- 設計文書の、重ねた Possession の項（「別のターンに予約されたものは予約された順に行う」）: エンジンは直前のターンのプレイヤーのものから行い、Q-0011 の回答には従わない、と直した（レビュー A の求め 1）。ルールの仮定の表の 39 も同じ。
- 回数を足す決まりを植えても同じ対局になる、という文（2023 年のエラッタの回の2か所）: 列の容量が 4 なので同じではない、と直した。レビュー A の3ターンの対局をテスト `possessions_played_twice_in_three_turns_drop_no_turn` にした（レビュー A の求め 3）。
- `turn.rs` の `previous_was_mine` の説明: 古い Seaside2nd の条件を今の規則として書いていた。2023 年のエラッタの制限が規則で、2人戦で Outpost と Possession だけなら古い条件と同じになることを型のテストが示す、と直した（レビュー B の求め 2）。
- 前の回の古い行: 植えた誤りの P19、大きさの `State 5738`、`drawn_seen` が `State` を増やしたという文、大きさの表（下）。
- Q-0011 の 203 と 40（と、エラッタの前の 65 と 0）: ブランチの外の下書きの型の数なので外した。

### 私的に見る手順を私的なまま固定する

観測の検査は、エンジンが手順に付けた見え方を読んで比べるので、私的な手順を公開の手順で書いたフックは、どの検査も通る（レビュー A の植え R22 は 356 のテストと2つの検査を通った）。テストの道具 `selfcheck::kit` に、2つの世界の検査を足した。`worlds` は、見る側が見ていない2つの場所の札を入れ替えた2つの対局を作り、`alike` は同じ手で両方を進め、見る側の次の自分の決定まで、決定ごとに見る側の観測を比べる。`drawing` は、引く札と手札の札を入れ替えた世界を作る（引いた後は2つの世界の手札が同じなので、引く手順だけが世界を見分けさせうる）。

受け入れる 29 種のフックのうち、持ち主だけか持ち主と操る人が見る手順（`Vis::Owner` の `draw`、`look_top`、`look_discard`、`discard_to_deck`、`topdeck`、`place_known`）か、一番上だけを見せる手順（`Vis::TopOnly` の `discard_selected`）を使うものを `rg` で全部挙げ、それぞれを公開の兄弟の手順（`top_to_hand`、`reveal_in_place`、`reveal_discard`、`discard_to_deck_shown`、`reveal_topdeck`）に替えるか、見え方を公開に広げる植えを1つずつ入れて、`cargo test --locked --lib` を動かした（未追跡の `scratch/plants.py`）。

| カード | フック | 手順 | 植え | 落ちるカードのテスト（落ちたテストの数） |
|---|---|---|---|---|
| Caravan | `play` | `draw` | `top_to_hand` | `the_card_caravan_draws_when_played_is_hidden_from_the_other_player`（1） |
| Caravan | `NextTurn` | `draw` | `top_to_hand` | `the_next_turn_draw_shuffles_when_the_deck_is_empty_and_only_its_owner_sees_it`（1） |
| Village | `play` | `draw` | `top_to_hand` | `the_card_village_draws_is_hidden_from_the_other_player`（1） |
| Smithy | `play` | `draw` | `top_to_hand` 3 回 | `the_cards_smithy_draws_are_hidden_from_the_other_player`（2） |
| Market | `play` | `draw` | `top_to_hand` | `the_card_market_draws_is_hidden_from_the_other_player`（1） |
| Laboratory | `play` | `draw` | `top_to_hand` 2 回 | `the_cards_laboratory_draws_are_hidden_from_the_other_player`（2） |
| Moat | `play` | `draw` | `top_to_hand` 2 回 | `the_cards_moat_draws_are_hidden_from_the_other_player`（2） |
| Witch | `play` | `draw` | `top_to_hand` 2 回 | `the_cards_witch_draws_are_hidden_from_the_other_player`（2） |
| Merchant | `play` | `draw` | `top_to_hand` | `the_card_merchant_draws_is_hidden_from_the_other_player`（1） |
| Council Room | `play`（自分） | `draw` | `top_to_hand` 4 回 | `council_room_draws_four_gives_a_buy_and_the_other_player_draws_one`（3） |
| Council Room | `play`（相手） | `draw` | `top_to_hand` | `council_room_draws_four_gives_a_buy_and_the_other_player_draws_one`（1） |
| Harbinger | `play` | `draw` | `top_to_hand` | `the_card_harbinger_draws_is_hidden_from_the_other_player`（1） |
| Harbinger | `play` | `look_discard` | `reveal_discard` | `the_other_player_learns_nothing_from_the_look_through_the_discard_pile`（1） |
| Harbinger | `play` | `look_discard` | `Plan::look_discard` が `RevealDiscard` を作る（R22） | `the_other_player_learns_nothing_from_the_look_through_the_discard_pile`（1） |
| Harbinger | `FromDiscard` | `discard_to_deck` | `discard_to_deck_shown` | `harbinger_hides_the_card_and_shows_a_new_top`（1） |
| Poacher | `play` | `draw` | `top_to_hand` | `the_card_poacher_draws_is_hidden_from_the_other_player`（1） |
| Poacher | `DiscardPerEmpty` | `discard_selected` | `Move::DiscardMany` を公開に | `poacher_shows_the_number_discarded_and_the_top_card_only`（13） |
| Cellar | `Discard` | `discard_selected` | `Move::DiscardMany` を公開に | `cellar_shows_the_number_discarded_and_the_top_card_only`（13） |
| Cellar | `Discard` | `draw` | `top_to_hand` を枚数だけ | `cellar_shows_the_number_discarded_and_the_top_card_only`（1） |
| Militia | `DiscardDown` | `discard_selected` | `Move::DiscardMany` を公開に | `militia_shows_the_number_discarded_and_the_top_card_only`（13） |
| Sentry | `play` | `draw` | `top_to_hand` | `the_card_sentry_draws_is_hidden_from_the_other_player`（1） |
| Sentry | `play` | `look_top` | `reveal_in_place` | `sentry_shows_the_owner_only_the_cards_it_keeps`, `the_order_of_the_cards_sentry_puts_back_is_hidden_from_the_other_player`（2） |
| Sentry | `Order` | `place_known` | `Move::PlaceKnown` を公開に | `the_other_player_loses_track_of_the_cards_sentry_puts_back_in_order`（2） |
| Library | `Next` | `draw` | `top_to_hand` | `library_may_set_aside_each_action_and_discards_them_after`（8） |
| Library | `Skip` の欄 | `holds!` の `drawn` | 欄を公開の札として宣言 | `a_sample_at_the_other_player_s_library_decision_round_trips_and_steps`, `a_sample_at_the_other_player_s_library_decision_round_trips_and_steps_with_the_players_swapped`, `the_card_library_drew_is_hidden_from_the_other_player`, `the_card_library_drew_is_hidden_from_the_other_player_with_the_players_swapped`（10） |
| Artisan | `PutBack` | `topdeck` | `reveal_topdeck` | `the_card_artisan_puts_back_is_hidden_from_the_other_player`（1） |

落ちたテストの数には、カードのテストでないものも入る（引く枚数を変える植えは、フックが書く手順の数を確かめる `each_hook_writes_the_frames_setup_counts` も落とす）。`Move::DiscardMany` と `Move::PlaceKnown` には公開の兄弟の手順がないので、見え方を広げた。29 種でそれを使うのは表のフックだけである。`place_known` を広げても、相手が前から見ていた位置の印が消えなくなるだけで、相手が見ていない位置では何も変わらない。そのため2つの世界の検査では見分けられず、両方の札を相手に見せてから並べ直すカードのテスト `the_other_player_loses_track_of_the_cards_sentry_puts_back_in_order` を足した（区画のテスト `row_place_known` も落ちる）。

何枚かを一度に捨てる手順と、同じ札を山札に置く手順は、同じ手なら2つの世界で同じ札が動くので、2つの世界の検査では見分けられない。この2つは、他の見る側が知る札を直接確かめるテストで固定した（Poacher には `poacher_shows_the_number_discarded_and_the_top_card_only` を足した）。

### 足したテスト

- 自己検査の `extra_turns` の数え方: `the_extra_turn_counters_count_each_kind_under_its_own_name`（`selfcheck.rs`）。1つの対局で Outpost のターン 1、Possession のターン 1、外れた Outpost のターン 1 を数え、Outpost だけの王国で Possession のターンが 0 であることを確かめる（レビュー A の植え R21 は、Outpost のターンを Possession のターンとして数えても何も落ちなかった）。R21 を植えると `test result: FAILED. 373 passed; 1 failed` で、このテストが落ちる。
- 列の容量と数える決まり: 上のレビュー A の3ターンの対局のテスト。回数を足す決まり（レビュー A の `cumulative_only`）を植えると `373 passed; 1 failed` でこのテストが落ち、列の容量を 2 にする植え（R08）では、これと `the_queue_takes_the_turn_the_page_s_rule_takes` の2つが落ちる。`ExtraTurns` の容量の説明に、追加ターンのカードや別の数える決まりを足す単位は容量を導き直す、と書いた。

### 同じ値になる植え（レビューで見つかったもの）

- R02（Possession の制限を、同じ人の Possession のターンの直後だけにする）: 2人戦で Outpost と Possession だけなら、Possession のターンが同じ人の Outpost のターンの直後に来ることはない。レビュー A の型の閉包で違いが 0、自己検査の行も同じだった。
- R04（`mine` から最初のターンの確かめを外す）: 最初のターンの前は列が空なので、確かめが働く場面がない。
- R24（Outpost が場に残る時だけ追加ターンを予約する）: 残らない Outpost の追加ターンは取る時に必ず外れるので、行われるターンは同じで、変わるのは `outpost_not_taken` の数だけである（レビュー A の `selfcheck 2000 200 1 1000`）。
- P19（Possession のターンを Outpost のターンより先に列に入れる）: 列は直前のターンのプレイヤーの項目から取るので、1つのターンから入る2つの項目（ターンのプレイヤーの Outpost のターンと、相手の Possession のターン）の列の中の順は、どちらが先に行われるかを変えない（レビュー A の再植えで、どのテストも落ちなかった）。

### 写していないことの確かめ

`python3 -I scratch/overlap.py origin/main...HEAD`（未追跡。足した行、コミットの文、PR の本文を、9冊のルールブックの文字起こしと、`sources/wiki-jp/` の 12 のページと比べる。英語の6語、日本語の12文字の並び）。この回の前の頭 dc731a4 では、足した行 2,930 のうち英語の並びのある行が 25、日本語は 0 だった（レビュー A の数と同じ）。B が挙げた 10 行（`caravan.rs`、`possession.rs`、`potion.rs`、`outpost.rs`、`obscheck.rs`、`turn.rs` のコメント）と、この回に足した行で並びのあったものを、私たちの言葉に書き直した。この回の頭では、足した行（`git diff origin/main...HEAD` の 3,416 行）のうち、英語の並びのある行が 15、日本語の並びのある行が 0、コミットの文は 0 だった。15 行は、2つのページを指す決まった呼び名の2行と、テストの名前の 13 行（関数の宣言 6、文書がその名前を書いた 7）である。テストの名前は、確かめる振る舞いをゲームのふつうの言い方（場に残る、Clean-up、ターンの始め）で述べた識別子なので残した。この回に足した文書の行のうち、2019 年のページの題と同じ 12 文字の並びになった呼び方と、手元のページと同じ 12 文字の並びになったもう1か所は、書き直した。

### 確かめたこと（この回）

release の例は、`git archive` で取り出した origin/main（57ebff9）、前の頭 dc731a4、この回の頭 13726e0（エンジンのコードは最後の頭と同じ。その後はテストと文書だけ）の写しでビルドし、1回ずつ動かした（未追跡の `scratch/rel/run.sh`。3つを並べて動かし、最初の 1 分の load average は 20.06）。比べる時は `seconds` と `load` の行を除いて `diff` した。

- 検査、書式、テスト（HEAD c948cee）: `cd engine && cargo clean` の後、`RUSTFLAGS="-D warnings" cargo check --locked --all-targets` と `cargo fmt --check` は終了コード 0。`cargo test --locked` は `test result: ok. 375 passed; 0 failed` と文書テストの `test result: ok. 2 passed; 0 failed` を出した（前の頭は 356 と 2）。`./check_mutations.sh` は `mutations: 34 of 34 rejected for the stated reason` と `unit tests: 375 passed` を出した。
- 植えた誤り: `python3 -I scratch/plants.py 3`（未追跡）で 28 の植えを1つずつ写しに入れ、`cargo test --locked --lib` を1回ずつ動かした。28 とも1つ以上のテストが落ちた。Sentry の2つは、`the_other_player_loses_track_of_the_cards_sentry_puts_back_in_order` を足した後に植え直した。表と各段の行は上にある。
- レビュー A のターンの並びの型（A の未追跡の `review_turns.rs` を、この回の頭の未追跡の写しに入れた）: `cargo test --release --locked --lib review_turn_model -- --nocapture` が `closure: nodes=433 transitions=41568 ends=20784 differences=0 choice_dependent=0 remaining_differs=0 longest_queue=3 dropped=0 ... stay_wrong=0 outpost_kept_without_turn=0 no_next_step=0 ...` と `paths: nodes=2353 transitions=225888 ends=112944 differences=0 ...` を出した。A の報告の行と同じである。
- 基本セットの対局は変わらない（origin/main と比べた）: `selfcheck 100000 2000 20261216 1000 26`、`selfcheck 50000 1000 4242 1000 26`、`obscheck 3000 5 60000 20261216 1000 26` は、どれも終了コード 0。違いは、レビュー A が説明したものだけだった。`maxima` の `pinned_bound` が 61 から 31（上限の式を前の回で決め直した）、シード 20261216 の Uniform の `stack` が 9 から 10（Harbinger の捨て札を調べる手順）、値が 0 の新しい `extra_turns` の行、観測の検査の 0 の新しい行と `possessed_worlds pairs=0`。前の頭 dc731a4 とは、3つとも全部の行が同じだった。この回の頭の基本セットの行は `selfcheck agent=Uniform games=100000 steps=51550664 decisions=39629238 turns=11871586 capped=0 panics=0 census_failures=0 invariant_failures=0` と `selfcheck agent=Greedy games=100000 steps=38855106 decisions=27427153 turns=7169144 capped=0 panics=0 census_failures=0 invariant_failures=0` である。
- 29 種: `selfcheck 100000 2000 20261216 1000` は終了コード 0 で、`selfcheck agent=Uniform games=100000 steps=51544895 decisions=39472985 turns=11960754 capped=0 panics=0 census_failures=0 invariant_failures=0`、`selfcheck agent=Greedy games=100000 steps=39163369 decisions=27405015 turns=7308832 capped=0 panics=0 census_failures=0 invariant_failures=0`、`extra_turns outpost=28753 possessed=155 queue_max=1 outpost_not_taken=183 possessed_not_taken=0`（Uniform）、`extra_turns outpost=137202 possessed=28637 queue_max=2 outpost_not_taken=7182 possessed_not_taken=2`（Greedy）、`replay games=2000 replays_equal=2000 copies_independent=2000` を出した。前の頭 dc731a4 の同じコマンドの出力（2023 年のエラッタの回の行と同じ）と比べると、両方のエージェントの `selfcheck`、`plays`、`decision_kinds` の行と、Greedy の `results` と `extra_turns` の行が違い、`maxima`、Uniform の `extra_turns`、`replay` の行は同じだった。Throne Room で使った Throne Room が Caravan か Outpost を使う対局で、外側の Throne Room が早く捨て札に行くためと読める。
- 変わったのがその対局だけであることの確かめ: 自己検査と同じ `run` を、29 種から Throne Room を除いた 28 種で動かす未追跡の例（`scratch/nothrone.rs`、`nothrone 100000 20261216`）を、前の頭とこの回の頭の写しでビルドして動かした。2つの出力は `seconds` と `load` の行を除いて全部同じで（`pool 28 cards`、`selfcheck agent=Uniform games=100000 steps=51375113 decisions=39384067 turns=11908702 capped=0 panics=0 census_failures=0 invariant_failures=0`、`selfcheck agent=Greedy games=100000 steps=38693245 decisions=27120890 turns=7242142 capped=0 panics=0 census_failures=0 invariant_failures=0` ほか）、どちらも終了コード 0 だった。Throne Room のない王国の対局は、この回で1つも変わっていない。
- 観測の検査（29 種）: `obscheck 3000 5 60000 20261216 1000` は終了コード 0 で、両方のエージェントで `failures=0 panics=0` と `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000` を出した。4つの二つの世界の検査は、どれも `equal` が `compared` と等しく `counters_differ=0` だった（`two_worlds pairs=60000 ... compared=8346426 equal=8346426`、`sampled_worlds pairs=59900 ... compared=6023777 equal=6023777`、`hand_worlds pairs=59902 ... compared=5358693 equal=5358693`、`possessed_worlds pairs=17322 ... compared=239651 equal=239651`、その中で Possession のターンに比べた手は `compared_possessed_as_possessor=15047 compared_possessed_as_possessed=54416`）。
- 大きさ: `cargo test --locked --lib print_sizes -- --nocapture` は `State 5734`、`Zones 3364`、`Own 894`、`ExtraTurns 12`、`Observation 5866` を出した。
- CI: 手元の `bash ci/run.sh`（shellcheck は uvx の shim）は HEAD c948cee で `=== summary: 5 check(s), 0 failed` を出し、194 秒で終了コード 0 だった。GitHub の `gh pr checks 21` は、この回の途中の頭 a4ec9dc で `ci pass 3m39s`（run 49872568368、エンジンの検査は 18:30:42Z から 18:33:51Z）だった。最後の頭の結果は PR の本文に書く。

## PR 21 の第2回のレビューの後で直したこと

PR 21 の第2回のレビュー（頭 950dfee、求め 2、提案 6）の求めに応じた回である。エンジンの振る舞いは変えない。変えたのは、コメント、文書、テスト、テストの道具だけである。数は、書き添えたコマンドの1回の実行の出力である。

### 場に出さずに持続カードを使う札

- 誤りだった文: 前の回の文は、今の文面の Band of Misfits と Way of the Mouse が、場に出さない Duration の効果を別の札がホストとして持つ札だとし、次の単位が保留効果の項目に印を足すと書いた。ユーザーが提供した 2025 年 2 月のエラッタのページ（日本語のドミニオン wiki）の表は、Band of Misfits、Overlord、Inheritance、Way of the Mouse が選べるのを持続でないカードに限る。Necromancer と Captain は前から持続でないカードだけを使う（Dominion-Nocturne-Rules の PDF 7 ページ目、Band of Misfits のページの関連カードの一覧）。ここまでに読んだページでは、場に出さずに持続カードを使う札は今はない。保留効果のホストは、いつもその持続カード自身である。そのため、1段の決まりに印は要らず、`keeps` も保留効果の項目もそのままでよい。ページから読んだことで、29 枚の外の札は作っていない。
- 直した所: `engine/src/zones.rs` の `Zones::staying` の説明、`engine/src/card.rs` の `Me::host` の説明、`engine/src/cards/seaside/caravan.rs` の `play` の説明。本書の G2（121 行）、F1（127 行）、予約の欄（895 行）、上の「表し方」、容量の最悪ケース（保留効果 25 個）、ルールの仮定の表 22、カードの単位で決める細部（Way of the Mouse の1文を、2025 年のルールに替えた）。`docs/rules/open-questions.md` の Q-0007 に、2025 年の表を足した。
- 探した語（`git grep -n -i -E "band of misfits|way of the mouse|misfits|stand-in|代わりに持つ|場に出さず|without entering play|ホストとして"`、`sources/` と `data/` を除く）。直さなかった所は、この PR が触らない文書である。`GLOSSARY.md` の「保留効果のホスト」の項（Supply の札を使った Band of Misfits と書く）、`docs/adr/0008-engine-language.md` と `docs/research/language-prototype-measurements.md` と `prototypes/` の M0 の試作（その試作の取り決めは、旧い文面の Band of Misfits が Supply の Caravan を使う）。範囲の外なので統括に知らせる。
- 次の単位が扱うこと: 2025 年のルール。持続カードか、それを再使用した札（Throne Room など）がターンの終わりに場にない時、その分の使用時効果は失われる（2025 年 2 月のエラッタのページの「持続に関するルール変更」）。

### 先に見せてから私的に動かす植え

- 第2回のレビューの H12（Poacher が手札を先に見せてから捨てる）は、375 のテストを通り、持ち主が手札に残す札を全部、相手に見せた。この回の最初のテストも H12 を通した。原因は、私的な手順が手札から札を出す時の印の扱いにある。見せていない手順で札が手札を出ると、相手の印は、手札の各種類から1枚ずつ減る（`Zones::take` の `forget_one_of_each`）。手札が各種類1枚なら、1回の捨てで印が全部消える。そのため、残る札の確かめは、捨てる枚数より多い同じ種類を残す手札で行う。Poacher、Cellar、Militia、Artisan のテストはそうした。
- 確かめ方: 残した札を `Game::known(viewer, at)`（見る側が知るその区画の札の数）で数え、0 を求める。
- 第1回の直しの表の 24 のフックのそれぞれに、「手順が札を取る区画を、先に見せる」植えを入れた（未追跡の `scratch/plants.py` の RF01 から RF24。引く手順は山札の上、`look_top` と `place_known` は山札の上、`look_discard` と `discard_to_deck` は捨て札、`discard_selected` と `topdeck` は手札）。`cargo test --locked --lib` を1回ずつ動かした。落ちたテストは、見せる側の確かめだけを書く（`each_hook_writes_the_frames_setup_counts` は手順の数を数えるので、全ての引く手順の植えでも落ちるが、見え方の確かめではない）。

| カード、フック | 手順 | 植え（先に見せる） | 落ちるテスト（落ちた数） |
|---|---|---|---|
| Artisan `PutBack` | `topdeck` | 手札を見せてから置く | `artisan_leaves_the_cards_kept_in_hand_hidden_from_the_other_player`（4） |
| Cellar `Discard` | `discard_selected` | 手札を見せてから捨てる | `cellar_leaves_the_cards_kept_in_hand_hidden_from_the_other_player`（5） |
| Cellar `Discard` | `draw` | 山札の上を見せてから引く | `the_cards_cellar_draws_are_hidden_from_the_other_player`（3） |
| Council Room（自分） | `draw` | 同上 | `the_four_cards_council_room_draws_are_hidden_from_the_other_player`（3） |
| Council Room（相手） | `draw` | 同上 | `the_card_council_room_gives_the_other_player_is_hidden_from_the_player`（3） |
| Harbinger `play` | `draw` | 同上 | `the_card_harbinger_draws_is_hidden_from_the_other_player`（2） |
| Harbinger `play` | `look_discard` | 捨て札を見せてから見る | `harbinger_shows_the_other_player_only_the_top_of_the_discard_pile`（3） |
| Harbinger `FromDiscard` | `discard_to_deck` | 捨て札を見せてから山札へ | `harbinger_shows_the_other_player_only_the_top_of_the_discard_pile`（1） |
| Laboratory | `draw` | 山札の上を見せてから引く | `the_cards_laboratory_draws_are_hidden_from_the_other_player`（2） |
| Library `Next` | `draw` | 同上 | `the_cards_library_draws_are_hidden_from_the_other_player`（8） |
| Market | `draw` | 同上 | `the_card_market_draws_is_hidden_from_the_other_player`（2） |
| Merchant | `draw` | 同上 | `the_card_merchant_draws_is_hidden_from_the_other_player`（2） |
| Militia `DiscardDown` | `discard_selected` | 手札を見せてから捨てる | `militia_leaves_the_cards_kept_in_hand_hidden_from_the_attacker`（3） |
| Moat | `draw` | 山札の上を見せてから引く | `the_cards_moat_draws_are_hidden_from_the_other_player`（2） |
| Poacher `play` | `draw` | 同上 | `the_card_poacher_draws_is_hidden_from_the_other_player`（2） |
| Poacher `DiscardPerEmpty` | `discard_selected` | 手札を見せてから捨てる（レビューの H12） | `poacher_leaves_the_cards_kept_in_hand_hidden_from_the_other_player`（1） |
| Sentry `play` | `draw` | 山札の上を見せてから引く | `the_card_sentry_draws_is_hidden_from_the_other_player`（2） |
| Sentry `play` | `look_top` | 上の2枚を見せてから見る | `the_order_of_the_cards_sentry_puts_back_is_hidden_from_the_other_player`（4） |
| Sentry `Order` | `place_known` | 上の2枚を、二番目を上に置く時だけ先に見せる | 落ちない（同じ値。下） |
| Sentry `Order` | `place_known` | 上の2枚を、どの答えでも先に見せる | `the_cards_sentry_puts_back_in_their_order_are_hidden_from_the_other_player`（1） |
| Smithy | `draw` | 山札の上を見せてから引く | `the_cards_smithy_draws_are_hidden_from_the_other_player`（2） |
| Village | `draw` | 同上 | `the_card_village_draws_is_hidden_from_the_other_player`（2） |
| Witch | `draw` | 同上 | `the_cards_witch_draws_are_hidden_from_the_other_player`（2） |
| Caravan `play` | `draw` | 同上 | `the_card_caravan_draws_when_played_is_hidden_from_the_other_player`（2） |
| Caravan `NextTurn` | `draw` | 同上 | `the_next_turn_draw_shuffles_when_the_deck_is_empty_and_only_its_owner_sees_it`（2） |

- 落ちない植えは1つ（RF19）。Sentry の `Order` で、二番目を上に置く時だけ先に上の2枚を見せる植えは、同じ値である。`place_known` が動かす範囲（元の位置から上の位置まで）の相手の印を外すので、見せた印は同じ手順の中で消える。どの答えでも先に見せる植え（RF19b）は、一番目を上に置く答えのテストで落ちる。
- 最初の実行で、2つの植えが落ちなかった。Harbinger の `discard_to_deck`（RF08）と Poacher（RF16）である。Harbinger は、各種類1枚の捨て札で確かめていたので、私的な移動の印の減りで消えた。手札と捨て札に同じ種類を複数枚持たせて直し、植え直して落ちることを確かめた。

### テストの道具と、足したテスト

- `selfcheck::kit::drawing(piles, card, n)`: 引く枚数 `n` を取り、引く位置ごとに2つの世界で違う札を置く（手札の `n` 枚と山札の上の `n` 枚を入れ替える）。第2回のレビューの H11（Smithy の2枚目以降を公開にする）は、前は手順の数を数えるテストだけが落ちた。今は `the_cards_smithy_draws_are_hidden_from_the_other_player` が落ちる。引く札の Smithy（3）、Laboratory（2）、Moat（2）、Witch（2）の呼び出しは枚数を渡す。
- Sentry: 見る2枚をどちらも深い札と入れ替え、二番目を上に置く答えと一番目を上に置く答えで1回ずつ動かす（`the_order_of_the_cards_sentry_puts_back_is_hidden_from_the_other_player`、`the_cards_sentry_puts_back_in_their_order_are_hidden_from_the_other_player`）。H05（一番目に見た札を公開にする）は、前はフレームの数のテストだけが落ちた。今は、この2つのテストが落ちる。
- 足した二つの世界のテスト: Council Room の自分の4枚（`the_four_cards_council_room_draws_are_hidden_from_the_other_player`）と相手の1枚（`the_card_council_room_gives_the_other_player_is_hidden_from_the_player`）、Cellar（`the_cards_cellar_draws_are_hidden_from_the_other_player`）、Library（`the_cards_library_draws_are_hidden_from_the_other_player`）。
- 足した残る札のテスト: `poacher_leaves_the_cards_kept_in_hand_hidden_from_the_other_player`、`cellar_leaves_the_cards_kept_in_hand_hidden_from_the_other_player`、`militia_leaves_the_cards_kept_in_hand_hidden_from_the_attacker`、`artisan_leaves_the_cards_kept_in_hand_hidden_from_the_other_player`、`harbinger_shows_the_other_player_only_the_top_of_the_discard_pile`。
- 自己検査の `extra_turns` の行: `the_printed_extra_turns_line_carries_each_counter_under_its_own_name`。5つの数が全部違う `Report` と、Outpost と Possession の両方を行う6局の `run` の報告で、印刷した各名前の数を、対応する欄と比べる。第2回のレビューの K03（2つの数を入れ替えて印刷する）を植えると、このテストだけが落ちる。

### 問いと文の整理

- Q-0017: 下書きの型に頼った最後の文を外し、Q-0011 との関係を書いた。エンジンは、Possession の「2回続け」と Outpost の「3回続け」を、どちらも直前のターンから見る。Q-0011 でエンジンが従うページの決まりも、その読みの上に立つ。B を選んだ時に Q-0011 の例が変わるかは測っていない。Q-0011 の「エンジンの今」にも、「続けて」を Q-0017 の A で数えると書いた。
- Q-0016: よく起きる場合（1ターンに使った2枚目の Outpost）を、最小の例（Village の後に Outpost を2枚）と、エンジンの今（1枚目だけ残る。テスト `of_two_outposts_in_one_turn_only_the_first_stays`）ともう1つの答え（2枚とも残る）で、先に書いた。
- Q-0018: Possession のページの本文（ほかの追加ターンのカードとの兼ね合いを述べる節）を、脚注と並べて書いた。本文の字のとおりなら、操られたターンの後の Outpost のターンは行う。
- `ExtraTurns` の容量の説明と、`possession.rs` のテストの説明から、レビューの名前を外した。

### 確かめたこと（この回）

release の例は、`git archive` で取り出した前の頭 950dfee と、この回の頭 57fa63e の写しでビルドし、1回ずつ動かした（未追跡の `scratch/rel950`、`scratch/relhead`。他の作業と同じ機械で動かしたので、`seconds` の行は参考にしない）。比べる時は `seconds` の行を除いて `diff` した。

- 検査、書式、テスト（HEAD 57fa63e。この回の後の頭はエンジンのコードが同じ）: `cd engine && cargo clean` の後、`RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は終了コード 0。`cargo test --locked` は `test result: ok. 386 passed; 0 failed` と文書テストの `test result: ok. 2 passed; 0 failed` を出した（前の頭は 375 と 2。足したテストは 11）。`./check_mutations.sh` は `mutations: 34 of 34 rejected for the stated reason` と `unit tests: 386 passed` を出した。
- エンジンの振る舞いが変わっていないこと: `git diff 950dfee..HEAD -- engine/src` が触る 20 のファイルについて、テストの部分（最初の行頭の `#[cfg(test)]` から最後まで）と `//` で始まる行を取り除いて比べた（未追跡の `scratch/nobehavior.py 950dfee HEAD`）。`files=20 different=0` を出した。`selfcheck 100000 2000 20261216 1000` と `obscheck 3000 5 60000 20261216 1000` を950dfee の写しとこの回の写しで動かし、`seconds` の行を除いて `diff` した。どちらも差がなく、終了コード 0 だった。`selfcheck agent=Uniform games=100000 steps=51544895 decisions=39472985 turns=11960754 capped=0 panics=0 census_failures=0 invariant_failures=0`、`selfcheck agent=Greedy games=100000 steps=39163369 decisions=27405015 turns=7308832 capped=0 panics=0 census_failures=0 invariant_failures=0`、`obscheck agent=Uniform games=3000 capped=0 steps=1546041 ... failures=0 panics=0`、`two_worlds pairs=60000 ... compared=8346426 equal=8346426`、`sampled_worlds pairs=59900 ... compared=6023777 equal=6023777`、`hand_worlds pairs=59902 ... compared=5358693 equal=5358693`、`possessed_worlds pairs=17322 ... compared=239651 equal=239651`。
- 植えた誤り: `python3 -I scratch/plants.py 4`（未追跡）で、29 の植えを1つずつ写しに入れ、`cargo test --locked --lib` を1回ずつ動かした。表の 24 の行（RF01 から RF24）に、RF19b と、レビューの H05、H11、H12、K03 を足した。RF19 を除く 28 で、1つ以上のテストが落ちた。RF07、RF08、RF19b は、Harbinger の確かめを直した後に3つだけ動かし直した。
- 写していないことの確かめ（`python3 -I scratch/overlap.py origin/main...HEAD --body <本文>`）: 数は PR の本文に書く。

## Throne Room で2回使った Bandit の読みの直し（観測の検査の単位、シード 20261218）

ブランチ `m1/obs-throne`。他の PR のレビュー役が、誰も動かしていなかったシードで観測の検査を動かし、`two_worlds` が落ちるのを見つけた。直したのは検査（`engine/src/obscheck.rs`）の読みで、エンジン、観測、`determinize`、見た印、合法手は変えていない。数はどれも、書き添えたコマンドの1回の実行の出力である。

### 起きたこと

- 再現: main の 2c6bfee で `cd engine && ./target/release/examples/obscheck 3000 5 60000 20261218 1000` を1回動かし、終了コード 1 だった。`two_worlds pairs=60000 differ_at_start=38517 depth=0 compared=7737055 equal=7737055 told_apart=54820 observations_differ=49861 forgotten=4958` と `first_failure pair 55057: the viewer can tell, the observations agree, at Action/0 after Throne Room/0 Card(CardId(1))` を出した（`CardId(1)` は Bandit）。`told_apart` は `observations_differ` と `forgotten` の和より 1 多く、落ちた組はこの1組だけだった。
- 組 55057 の対局（一時の出力を `step_both` に足して読んだ。コミットしていない）: 王国は Throne Room、Moat、Bandit、Outpost、Laboratory、Chapel、Cellar、Merchant、Poacher、Possession。見る側は P1 で、`auto_single` は無効。22 ターン目に P1 が Throne Room で Bandit を2回使った。1回目と2回目は、P0 の山札の上の2枚ずつを公開して捨てる。世界 A では Copper と Curse、次に Copper と Estate、世界 B では Estate と Curse、次に Copper 2 枚だった。4枚の中身は同じで、2枚ずつの分け方だけが違う。二つの世界の検査の偶然は、相手の捨て札の一番上に、捨てた札の中で番号の最も小さい種類を出す。そのため、1回目の後の一番上は A で Copper、B で Estate になった。手の後の P0 の捨て札は、どちらも Copper 2 枚、Estate、Curse で、4枚とも見た印があり、一番上は Copper だった。P0 の手札と山札の、P1 に見えない札を合わせた中身も、どちらも Copper 8、Silver 1、Estate 3、Curse 2、Cellar 2、Merchant 1 で同じだった。観測は等しく、検査の読みだけが、一番上に出た札の数え（A は Copper 2 回、B は Estate と Copper）で違った。
- 縮めた対局（テスト `throne_room_bandit_splitting_the_same_four_cards_otherwise_reads_the_same`）: P0 は Throne Room と Bandit だけを持ち、P1 は手札がなく、山札に4枚だけを持つ。二つの世界は、その4枚を上の2つの順に持つ。P0 が Throne Room で Bandit を使うと、二つの世界は一つの `State` に行き着く（テストの `assert_eq!(a, b)`）。2c6bfee にこのテストだけを足したコミット 85813eb で `cargo test --locked --lib throne_room_bandit_splitting` を1回動かすと、`assertion left == right failed: the viewer can tell, the observations agree` で落ちた。

### どの種類の誤りか

検査の定義の誤り（ブリーフの (c)）である。漏れ（(a)）でも、観測の欠け（(b)）でもない。

- 決め手: 縮めた対局では、二つの世界が手の後に同じ `State` になる。状態が同じなら、見る側がその状態について知れることは同じで、観測も行も合法手も同じになる。違うのは、手の途中で捨て札の一番上に何が出たか、という過去だけである。
- 決めるルール: 公開した札は全員が見る（Dominion2nd の PDF 8 ページ目）。捨て札は一番上だけが見え、それより下の順は意味を持たない（同 9 ページ目。Q-0004 の分かっていることにも書いた）。エンジンは捨て札を種類ごとの枚数と公開の一番上で持ち（`zones.rs` のモジュールの説明）、札が捨て札を離れた後の一番上も、残りから `Chance` で決め直す（Q-0004 の仮定）。そのため、2回の捨ての間に一番上だった札は、後のどの状態にも、どのルールの読みにも残らない。見る側が知ってよいことは、Bandit が公開した4枚と、それぞれが捨て札か廃棄置き場のどちらに行ったかと、手の後の一番上で、観測はそれを全部持つ。
- 組 55057 でも同じで、二つの世界の観測は等しく、見る側に見えない札の中身も上のとおり同じだった。

### 原因

`step_seen` は、フレームが捨て札を変えるたびに、その後の一番上を読む（`TOP`）。読みの比べ方は、PR 17 の統合の単位で、同じ手の中で動詞ごとに見せた札を数として比べる形にした（順を問わない。上の「二つの世界の検査」の節）。表向きの捨て（`discard face up`）の後の一番上は、そのフレームが見せた札の1枚で、見る側に新しいことを教えない。ところが、1つの手の中で同じ捨て札に表向きの捨てが2回ある時、一番上に出た札の数えは、手が札を2回にどう分けたかで変わる。分け方は状態に残らないので、同じ状態に行き着く二つの世界を「見分けられる」と読んでしまった。

### いつから、なぜ見落としたか

- 縮めたテストを、検査を変えたコミットとその前で1回ずつ動かした（未追跡の `scratch/bisect-one.sh`。各コミットを `git archive` で取り出し、テストを足して `cargo test --locked --lib throne_room_bandit_splitting` を動かす）。15f49df（手の中の出来事を読み始めたコミット。比べ方は順まで比べた）、5fde909、adf258d、e483e9a、bde3201、8e566ba、5612019、f574bd1、2eb04d1、2c6bfee（15f49df から後に検査を変えたコミットと、main の頭）の 10 のどれでも、`the viewer can tell, the observations agree` で落ちた。その前の c9b16bf には読みがなく（`cannot find type Read`）、区画だけを比べるので、同じ状態に行き着く組では落ちえない。持ち込んだのは PR 17 の統合の単位（ブランチ `m1/integration`）である。
- 15f49df は読みの順まで比べた。adf258d（同じ単位）は、シード 20261216 の組 12661（Throne Room の Bandit が同じ4枚を逆の順で公開した組）で落ちたのを見て、比べ方を順を問わない数えにし、同じコミットで一番上の読みを足した。2回の捨てが同じ2組を入れ替えるだけなら、一番上の数えも入れ替わるだけで等しいが、4枚の分け方が違うと等しくない。入れ替えの1例から一般化し、分け方の違いを考えなかった。
- レビューが見落とした理由: PR 17 の3回目のレビューは、検査に見すぎる読みを植え（Bureaucrat の戻しと Moat の公開を手札全部として読む植え R13 と R14）、Throne Room で Bandit を使う組も手で作った（その報告による）。ただし、手で作った組では観測とログを比べただけで、一つの状態に2つの道で行き着く組に、検査自身の読み（`Read`）を当てたレビューはなかった。読みのテスト（`the_reading_of_the_steps_holds_each_public_event_of_the_base_set`）は Bandit を1回だけ使う。60,000 組の例（`obscheck 3000 5 60000 <シード> 1000`）は、それまでのレビューで、この誤りを持つ頭で8つのシードが終了コード 0 で通った。報告はどれも `.orchestrate/dominion-engine/reports/` にある。20261216 と 777001 は PR 17 の3回目のレビュー（頭 dbc20fe）の `review-pr17-r3.md` の 17 行目、31415926 は同じ報告の 16 行目、8675309 は4回目（頭 306fd6a）の `review-pr17-r4.md` の 16 行目、5150 は PR 19 の5回目（頭 ce44c54）の `review-pr19-r5.md` の 33 行目（終了コードは同じ節の 29 行目）、918273645 は PR 21 のレビュー A（頭 dc731a4）の `review-pr21-a.md` の 102 行目、314159265 は PR 21 の2回目（頭 950dfee）の `review-pr21-r2.md` の 117 行目、20261217 は PR 24 のレビュー（頭 dba251a）の `review-pr24.md` の 10 行目である。6つの頭はどれも adf258d を含む（`git merge-base --is-ancestor adf258d <頭>`）。この節の前の版は、通ったシードを 20261216 と 777001 の2つと書いたが、誤りだった（PR 26 の2回目のレビュー）。いま測ると、main は 31 のシードのうち 10 で落ちる。内訳は、この単位の最初の作業の 21 のシード（20261218 から 20261238、下の「起きる頻度」）のうち 6 と、PR 26 のレビューの 10 のシード（7300001 から 7300010、main の c4ad55e の写しで `obscheck 3000 5 60000 <シード> 1000` を1回ずつ）のうち 4 である。レビューの4つは `two_worlds`、`sampled_worlds`、`hand_worlds` に分かれ、どれも `the viewer can tell, the observations agree, at Action/0 after Throne Room/0 Card(CardId(1))` だった（その報告による）。
- 起きる頻度: main（2c6bfee の写しに、失敗を1行ずつ書き出す一時の出力を足した）で、20261219 から 20261238 の 20 のシードに `obscheck 3000 5 60000 <シード> 1000` を1回ずつ動かした。終了コード 1 は 5 つ（20261219、20261220、20261231、20261235、20261236）で、ほかの 15 は 0 だった。往復、サンプルの対局、ログの再生と、`sampled_worlds`、`hand_worlds`、`possessed_worlds` は、20 のどれでも落ちなかった。`step_both` は、組が1つ落ちると、後の組を相手の手が二つの世界で違う最初の手で止めるので、落ちたシードの2つ目からの失敗を数えきれない。止めずに `two_worlds` だけを動かす写しで数え直すと、失敗した組は 20261218 が1、20261219 が1、20261220 が2、20261231 が1、20261235 が1、20261236 が2だった。20 のシードの 120 万組で 7 組で、どれも `the viewer can tell, the observations agree` の、Throne Room が Bandit を選んだ手（`Throne Room/0 Card(CardId(1))`）の直後で、次の決定は Action/0 が 6 組、Throne Room/0 が 1 組だった。20261218 の組を合わせた 8 組を一時の出力で1組ずつ読み、どれも、違いは相手の捨て札の一番上の数えだけだった。

### 直し

`step_seen` は、フレームが表向きに捨てた札が一番上に出た時、その一番上を読まない（コミット b6d9622）。捨て札に向かう札の読みは、シャッフルの前と後で分ける（コミット 73aa272 と 37c1139。下の「2つ目の誤り」と「3つ目の誤り」）。表向きの捨ての札は、`discard face up` として読み続ける。何枚かを一度に捨てた時（`discard together`）、Clean-up、札が捨て札を離れた後の一番上は、ほかで見えない札を見せるので、前のとおり読む。獲得の後の一番上も、獲得した1枚なので分け方に左右されず、変えていない。

- 誰に何が変わるか: 変えたのは検査の読みだけで、観測、`determinize`、見た印、合法手、符号化した行（`encode.rs`、`dominion.layout`）は変えていない。行の版は上げない。
- 対局が変わらないこと: エンジンのコードは変えていないが、release の例を 13d174f の写しと頭の写しで1回ずつ動かし、`seconds` の行を除いて `diff` した（頭の写しは 5e86e02。その後のコミット 73aa272 が変えたのは検査の読みだけで、例 `selfcheck` と `batch` は検査の読みを使わない）。`selfcheck 100000 2000 20261216 1000` は 14 行が同じで（`selfcheck agent=Uniform games=100000 steps=51544895 decisions=39472985 turns=11960754 capped=0 panics=0 census_failures=0 invariant_failures=0`、Greedy は `steps=39163369 decisions=27405015 turns=7308832`）、`batch check 5 2000 200 200 20 1`（CI の大きさ）と `batch check 220 25000 2000 10000 300 20261216` もそれぞれ 14 行が同じで、どれも終了コード 0 だった（大きい方は `lossless games=220 capped=0 own=105078 other=105078 over=440 differences=0` と `two_worlds sampled=25000 opening=2000 states_differ=25609 rows_equal=27000` など）。
- 検査の何が変わったか: 読みを粗くすると、見る側が見分けられるのに観測が等しい誤り（観測の欠け）を見る力が弱まり、見分けられないのに観測が違う誤り（漏れ）を比べる組が増える。細かくすると逆になる。
  - 1つ目の直し（b6d9622）は読みを減らすだけなので、1か所で粗くなった。表向きに捨てた札の中から一番上を選ぶ決まりの誤りで、同じ手の後のフレームがその一番上を覆うものは、どの二つの世界の検査でも見えなくなった。PR 26 のレビューの植え P17（表向きに捨てた札のうち、隠れた手札にもある種類を一番上にする）は、古い読みでは約 120,000 組に1組で見え、新しい読みでは見えない（`throne_worlds` だけを 60,000 組、シード 3 と 7300001 で、失敗した組を全部数える写しで1回ずつ。古い読みは植えありで 19 組と 15 組、植えなしで 19 組と 14 組、新しい読みはどれも 0 組。動いた組は2つのシードで 119,831 組。その報告による）。この決まりは、下の「一番上の選び方の見張り」の区画のテストが守る。
  - 2つ目と3つ目の直し（73aa272、37c1139）は、捨て札に向かう札（`discard face up`、捨て札の一番上、`discard together`）の読みだけを、シャッフルの前と後で分けて細かくした。新たに見分ける組では、漏れを比べなくなる。
  - 何を動かしたか（PR 26 のレビュー、その報告による）: 17 の植え（P01 から P17）を main と頭の写しに1つずつ入れ、`cargo test --locked --lib` と、例 `obscheck 200 2 4000 3 400`（どの検査も 4,000 組）を動かした。main が捕まえた植えは、頭もすべて捕まえた。頭だけが捕まえたのは P02（`discard_aside` が空の捨て札にだけ一番上を置く）で、`throne_worlds` と2つの縮めたテストが落ちた。どちらも捕まえなかったのは P10（Bandit の2回目の捨ての後、隠れた手札の1枚を印なしで捨て札へ動かす）と P17 である。P02 と P17 は、この回に広げた区画のテストが捕まえる（下の「一番上の選び方の見張り」）。

### 同じ原因の仲間と、届くようにした検査

Throne Room が使える 28 種（29 種のうち Gardens は Action でない）について、2回の使用が1つの手の中で同じ捨て札に表向きの捨てを2回するかを、カードのファイルの手順から読んだ（推論。下の検査で確かめた）。

- Bandit: 使用ごとに、公開した札を表向きの脇の群からまとめて捨てる。2回の使用は1つの手に入るので、この原因に当たる。Vassal が Throne Room をめくって使う時と、Possession で操るターンに使う時も同じである。
- Library: 脇に置いた Action を最後にまとめて捨てるが、2回目は手札が7枚なので引かず、捨てる札がない。脇に置くかどうかの決定で手も分かれる。
- Sentry と Vassal: 表向きの捨ては1枚ずつで、一番上は捨てたその札なので、分け方によらない。
- Cellar、Poacher、Militia を受けた人: 何枚かを一度に捨てる（`discard together`）。一番上はほかで見えない札を見せるので読み続け、観測も印を付ける。
- Harbinger: 捨て札から山札へ動かし、残りから一番上を決め直す。ほかで見えない札を見せるので読み続ける。
- ほかの 20 種（Throne Room 自身を含む）: 表向きの捨てをしない。獲得の一番上は1枚ずつである。

組み立てたテスト:

- `throne_room_bandit_splitting_the_same_four_cards_otherwise_reads_the_same`: 上の縮めた対局。
- `the_bandit_split_reads_the_same_through_vassal_and_in_a_possessed_turn`: Vassal が Throne Room をめくって使い、Throne Room が Bandit を2回使う組（見る側は使う人）と、Possession で P0 が操る P1 のターンに、P1 の Throne Room が P0 に Bandit を2回使う組（見る側は操られる P1）。どちらも一つの状態に行き着き、読みも等しい。最初の作業では、直しを外すと、どちらも `can tell, the observations agree` で落ちた（1組ずつ外して確かめた）。2回目の直しの後は、等しい状態で読みが違うので、そのことを告げる文で落ちる（下の「等しい状態で読みが違う時の文」）。
- `a_bandit_play_after_a_shuffle_is_read_apart_from_the_play_before_it` と `draws_on_either_side_of_a_shuffle_into_one_hand_read_the_same`: 下の「2つ目の誤り」と「3つ目の誤り」の縮めた対局。2回の使用の間にシャッフルが入る形は、Bandit のほか、表向きか一度に捨て、そのあと山札から取る札（Vassal、Cellar、Sentry、Poacher、Library）でも起きうる。直しは、捨て札に向かう札の読みを、どの札が動かしたかによらずシャッフルで分けるので、どの札にも同じに効く。

届くようにした検査 `throne_worlds`（`obscheck.rs`、例 `obscheck` の最後の検査）: 組ごとに、Throne Room が使える札を順に1つ選び、Throne Room とその札とほかの8種の王国（10種。その札が Throne Room 自身なら9種）で対局を進め、Action が残る Action の決定で、手番の人の手札に Throne Room とその札を公開で加える（Throne Room 自身なら2枚）。見る側でない人が山札の上の2、4、6、8枚のどれかを見る。見る側は、半分の組で決める人、半分で相手である。第1の世界は見る側の観測のサンプル、第2の世界は、各札の組の半分で、見る側の見ていない山札の位置に同じ札を別の順に置き（`reordered`）、残りの半分で相手の手札の外の隠れた札を配り直す。両方の世界は、最初に Throne Room でその札を使い（`Pair::script`）、そのあとは `two_worlds` と同じ検査で進む。

- テスト `throne_room_on_each_card_it_plays_observes_the_same_until_told_apart`（1,120 組）: `cargo test --locked --lib throne_room_on_each_card_it_plays -- --nocapture` は `throne_worlds pairs=1119 differ_at_start=816 depth=92272 compared=104430 equal=104430 told_apart=1093 observations_differ=984 forgotten=109 counters_differ=0` を出し、Throne Room が使った回数は、28 種のどれも見る側が使う時と相手が使う時の両方で 20 回以上だった（`throned_viewer/other` の行。最小は Possession の 20/20）。テストは 15 回を下限に確かめる。1 組は、Supply に札がなく飛ばした。
- 古い読みがこの検査に落ちる頻度: `throne_worlds` の約 3,000 組から 4,300 組に1組である（PR 26 のレビューが、最初の直しを外し、失敗した組を全部数える頭の写しで、`throne_worlds` だけを 60,000 組、1回ずつ動かした。シード 3 は 19 組で最初は組 4260、シード 7300001 は 14 組で最初は組 564。その報告による）。単体テストのシードでは早く落ち、直しを外した写しで同じテストを動かすと、`first_failure pair 564: the viewer can tell, the observations agree, at Treasure/0 after Throne Room/0 Card(CardId(1))` で落ちた（564 組目、テスト全体で 6.36 秒、`cargo test --locked --lib` の1回）。一方、例 `obscheck 200 2 4000 3 400`（4,000 組）は、同じ写しで終了コード 0 だった（同じ報告）。

### 届くようにした検査が見つけた2つ目の誤り（シャッフルをまたぐ読み）

最初の直し（b6d9622）と `throne_worlds` を入れた頭で、60,000 組の例を動かすと、`two_worlds` は通ったが、`throne_worlds` が動かした4つのシードの全部で落ちた（`obscheck 3000 5 60000 <シード> 1000` を1回ずつ、シード 20261218 から 20261221）。どれも `the observations differ where the viewer reads no difference, at Action/0 after Throne Room/0 Card(CardId(1)), in unknown` で（20261221 だけ `at Treasure/0`）、組は 25652、788、11990、21396 だった。今度は逆の向きで、観測は違うのに、検査の読みが違いを見ない。

- 組 788（シード 20261219。一時の出力で読んだ）: 見る側の P0 が Throne Room で Bandit を使う。P1 の山札は P1 だけが見た3枚で、上から Estate、Estate、Copper の世界と、Copper、Estate、Estate の世界である。1回目は2枚を公開して捨て、2回目は山札が1枚なので、捨て札（1回目の2枚を含む）を山札の下にシャッフルしてから2枚を公開して捨てる。手の全体で公開した4枚は、どちらの世界も Copper 2 枚と Estate 2 枚で同じだったが、シャッフルの後に捨てた2枚は Copper 2 枚と、Copper と Estate で違った。シャッフルの前に捨てた札は山札に入り、後に捨てた札が捨て札に残るので、見る側は捨て札の中身を知っていて、観測もそれを持つ（`discard_seen` が違う）。観測が正しく、読みが粗かった。
- 原因: 読みの比べ方（adf258d）は、手の中で見せた札を動詞とプレイヤーごとの数にまとめ、シャッフルの前と後を同じ数に入れた。main では、表向きの捨ての後の一番上の読みが、たまたまこの違いも数えていたので、表に出なかった。縮めたテスト `a_bandit_play_after_a_shuffle_is_read_apart_from_the_play_before_it`（P1 の山札に P1 だけが見た3枚、捨て札に Copper 4 枚。世界の偶然のシードを 0 から 15 まで動かし、検査と同じ判定をする）は、最初の直しの後の頭（コミット de51d4b）で `seed 1: the observations differ where the viewer reads no difference` で落ち、2c6bfee と 13d174f に足すと通る（未追跡の `scratch/bisect-one.sh` で1回ずつ）。
- 直し（コミット 73aa272）: 読みのまとめを、プレイヤーごとに、そのプレイヤーのシャッフルとシャッフルの間で分ける。シャッフルの間では順を問わず、またいだら別の読みになる。読みは細かくなるだけで、見分けられないとしていた組を見分けるようにする向きにしか変わらない。テスト `a_shuffle_forgets_only_what_went_to_the_discard_pile_before_it` の、手の全部を逆の順にしても等しいという確かめは、シャッフルをまたぐので、シャッフルの前だけを逆にして等しく、公開した札をシャッフルの後に動かすと等しくなく、相手の捨てを P0 のシャッフルの前後に動かしても等しい、という3つに替えた。
- 両方の直しの後、`throne_worlds` の 60,000 組は、同じ4つのシードで落ちなかった（`throne_worlds pairs=59901 ... compared=5569315 equal=5569315 told_apart=58404 observations_differ=53167 forgotten=5237 counters_differ=0` など。頭の写しに `throne_worlds` だけを動かす未追跡の例を足して1回ずつ）。

### 3つ目の誤り（2つ目の直しが広すぎた）

2つ目の直しの後の頭 73aa272 で 21 のシード（20261218 から 20261238）に `obscheck 3000 5 60000 <シード> 1000` を1回ずつ動かすと、20 は終了コード 0 で、20261236 だけが `throne_worlds` の組 8702 で `the viewer can tell, the observations agree, at Action/0 after Action/0 Card(CardId(15))` を出して終了コード 1 だった（`CardId(15)` は Library）。

- 組 8702（一時の出力で読んだ）: Possession で P1 が操る P0 のターンに、P0 が Library を使い、1枚ずつ引く。操る P1 は引いた札を見る。世界 A は Copper、Copper、シャッフル、Estate、世界 B は Estate、Copper、シャッフル、Copper と引いた。引いた札はシャッフルによらず手札に残るので、手札は同じで、観測も等しかった。2つ目の直しは、どの動詞の読みもシャッフルで分けたので、この組を見分けられると読んだ。
- 縮めたテスト `draws_on_either_side_of_a_shuffle_into_one_hand_read_the_same`: P0 が Possession で P1 のターンを操り、P1 の山札に1枚、捨て札に2枚（上は Copper。P0 は下の1枚を見ていない）。世界 A は山札が Copper で捨て札の下が Estate、世界 B はその逆である。P1 の Library が5枚から7枚まで1枚ずつ引くと、二つの世界は一つの状態に行き着く。73aa272 にこのテストを足したコミット c1890be で、`the viewer can tell, the observations agree` で落ちた。
- 直し（コミット 37c1139）: シャッフルで分けるのを、捨て札に向かう札（`discard face up`、捨て札の一番上、`discard together`）の読みだけにした。ほかの動詞（引いた札、公開して脇に置いた札、公開した手札など）は、行き先がシャッフルで変わらないので、前のとおり手の全体で順を問わずに比べる。`a_shuffle_forgets_only_what_went_to_the_discard_pile_before_it` には、山札から公開した札をシャッフルの後に動かしても等しい、という確かめを足した。

### 等しい状態で読みが違う時の文（2回目と3回目の直し）

PR 26 のレビューの勧めを受けて足した（コミット b9f35ec）。二つの世界の手の後の `State` が等しい（`==`。エンジンの型はどれも `PartialEq` を導くので、全部の欄を比べる）のに手の読みが違う時、検査は専用の文で落ちる。等しい状態は後のどの手でも見分けられないが、エンジンが手の途中で見せたものは、どの状態にも残らないことがある。そのため原因は2つありうる。検査の読みが、どの状態にも残らないものを読んでいる（検査の誤り）か、エンジンが手の途中で何かを見せた、または見せたものを記録しなかった（エンジンの誤り）かである。2回目の直しの文は、検査の誤りだと言い切っていた。PR 26 の2回目のレビューの植え P01（隠れた札の種類を、1つのフレームの間だけ一番上に見せる）と P02（古い一番上を残す）はどちらもエンジンの誤りで、その文を出したので、3回目の直し（コミット 40c911e）で文を次に替えた。判定は変えていない。

`the reads of the step differ on equal states (either the reading reads something no state keeps, or the engine showed something or failed to record something during the step: read the pair before deciding what to fix)`

- 判定の順（`read_apart`）: 観測が違えば通る。観測が等しく、違いがシャッフルの持っていった札だけ（`forgotten`）なら、前のとおり通る。そのほかで、状態が等しければこの文で落ち、状態が違えば前のとおり `the viewer can tell, the observations agree` で落ちる。通る組と落ちる組は前と同じで、変わるのは等しい状態で落ちる時の文だけである。縮めたテストも `step_both` と同じ `read_apart` を使う。
- 直しのある頭では、この文はどの実行にも出なかった（2回目の直しは下の「確かめたこと（2回目の直し）」、3回目の直しは PR 26 の本文）。
- この文で落ちたら、組を読んで、検査とエンジンのどちらを直すかを決める。読みは、表向きの捨ての後の一番上が捨てた札の中にあるというエンジンの決まりに依る（Q-0004）ので、その決まりを破るエンジンの誤りもこの文で出る。3回目の直しの頭（ebc1ee5）の写しに植えを1つずつ入れ、`cargo test --locked --lib` を1回ずつ動かした。P01 は `434 passed; 3 failed` で、`throne_room_on_each_card_it_plays_observes_the_same_until_told_apart` が `first_failure pair 116: the reads of the step differ on equal states (...), at Action/0 after Throne Room/0 Card(CardId(1))` で、`the_bandit_split_reads_the_same_through_vassal_and_in_a_possessed_turn` が `left: Err("the reads of the step differ on equal states (...)")` で落ちた。P02 は `433 passed; 4 failed` で、同じ `throne_worlds` のテストが組 116 でこの文で落ちた。2回目の作業が P02 の組 116 を一時の出力で読むと、一方の世界では2回目の捨てに入らなかった古い一番上（Copper）を読み、他方では2回目の捨てに入ったので読まず、手の後の状態は等しかった。
- 最初の直しを外した写し（ebc1ee5 に PR 26 のレビューの植え P00 を入れた。`cargo test --locked --lib` を1回）: `434 passed; 3 failed`。縮めたテスト `throne_room_bandit_splitting_the_same_four_cards_otherwise_reads_the_same` と `the_bandit_split_reads_the_same_through_vassal_and_in_a_possessed_turn` は `left: Err("the reads of the step differ on equal states (...)")` で落ちた。`throne_room_on_each_card_it_plays_observes_the_same_until_told_apart` は、前のとおり組 564 で `the viewer can tell, the observations agree` だった。3つ目の直しを外した写し（どの動詞もシャッフルで分ける。ebc1ee5 に、未追跡の `.scratch/tools/myplants.py` の `P00c_split_every_verb` を入れた）は `435 passed; 2 failed` で、`draws_on_either_side_of_a_shuffle_into_one_hand_read_the_same` がこの文で落ちた。
- 失敗した組を全部数える写し（2回目の作業。最初の直しを外し、`step_both` が組ごとに失敗を書き出し、前の組の失敗で後の組を止めない。未追跡の `scratch/countpatch.py`）で、60,000 組を1回ずつ動かした。`throne_worlds` のシード 3 は 19 組が落ち、等しい状態の文が 17 組、前の文が 2 組（組 5270、57574）だった。シード 7300001 は 14 組で、等しい状態の文が 11 組、前の文が 3 組（組 1012、46484、56230）だった。どちらの数も PR 26 のレビューの数え（19 組と 14 組）と同じである。`hand_worlds` のシード 7300001 は1組（組 12155）で、等しい状態の文だった。PR 26 のレビューが main で読んだ、手の前と後で状態が等しい組である。文を替えても、どの組がどちらの文で落ちるかは変わらない。
- 前の文の5組は、状態が手の前から違い、手の後も同じ所だけが違う組だった。同じ写しに、落ちた手の前と後で二つの状態の違う欄を書き出す一時の出力を足し（未追跡の `scratch/tracepatch.py`）、組を1つずつ動かした。組 5270、1012（見る側 P0）と 46484（見る側 P1）は、前も後も相手の山札（`P1.deck` または `P0.deck`）だけが違い、組 57574 と 56230 は相手の山札と捨て札（見た印と一番上は等しい）だけが違った。手の前の観測は等しかったので、どれも見る側に見えない所である。同じ出力で、等しい状態の文の組 4260 は、前は `P1.deck` が違い、後は等しかった。
- 等しい状態で `forgotten` として終わる組: 数える写しは、二つの状態が等しいのに、シャッフルが持っていった札だけの違いで終わった組も書き出す。最初の直しを外した写しで、`throne_worlds` のシード 3 は 144 組、シード 7300001 は 148 組、`hand_worlds` のシード 7300001 は 129 組だった。直しのある写し（b9f35ec に同じ数える出力だけを足した）でも、`throne_worlds` のシード 3 は 144 組、`hand_worlds` のシード 7300001 は 129 組で、失敗はどちらも 0 組だった。これらは前のとおり通る（見る側は札を見たが、状態はそれを残さない）。ただし、等しい状態の組はそこで比べるのをやめるので、その後の手はその組では調べない。

### 一番上の選び方の見張り（2回目と3回目の直し）

最初の直しの後、表向きに捨てた札の中から選ぶ一番上は、二つの世界の検査では読まない。この決まり（Q-0004 で採った、捨てた札の中から `Chance` が選び、隠れた札によらない）は、区画のテスト `the_top_after_a_bulk_discard_is_drawn_by_chance_from_the_cards_discarded`（`zones.rs`）が守る。前のテストは世界が1つで、手札と捨て札が空だったので、P17 を捕まえなかった（PR 26 のレビュー）。

- 2回目の直し（コミット c1d56cf と d652a91）: P0 の隠れた札（手札、公開の一番上の下の捨て札、山札）だけが違う二つの世界にした。一番上は、動きが返した札ではなく、捨て札の一番上（`discard_top`）から読む。これで P17 と P02 を捕まえたが、PR 26 の2回目のレビューの植え P18（表向きに捨てた札のうち、相手の手札にある種類を一番上にする）と P19（持ち主だけが見た山札の位置にある種類を一番上にする）は通した。P19 は、古い読みが `throne_worlds` の 60,000 組に約2組で捕まえ、新しい読みは捕まえない（シード 3 と 7300001 で、植えありの古い読みが 21 組と 16 組、植えなしが 19 組と 14 組、新しい読みはどれも 0 組。その報告による）ので、このテストだけが守る。
- 3回目の直し（コミット ebc1ee5）: 3つの場合（Clean-up、何枚かを一度に捨てる、脇の群の表向きの捨て）を、基準の世界と、隠れた場所を1つだけ変えた8つの世界で、6,000 のシードずつ動かす。隠れた場所は、P0 と P1 のそれぞれの、手札、公開の一番上（Estate）の下の捨て札、山札の誰も見ていない位置、持ち主だけが見た山札の位置の4つである。基準の世界はそのどこにも捨てる種類を持たず、ほかの世界は1か所だけに持つ（Clean-up は P0 の手札を全部捨てるので、そこでは P0 の手札はその場合の札だけ）。どの世界も、各場所の枚数、二つの捨て札の一番上と見た印は同じである。種類ごとの回数が、各世界と基準の世界の間で差の 5 標準偏差の内にあること、各世界で割合の 5 標準偏差の内にあること、捨てた種類だけが一番上に来ることを確かめ、差で落ちる時は変えた場所を名指す。
- 植えた誤り（ebc1ee5 の写しに1つずつ入れ、`cargo test --locked --lib` を1回ずつ）: P17 は `discard_aside: the top depends on P0's hand: kind 0 on top 6000 times with discarded kinds there and 1515 times without, of 6000`、P18 は同じ形で `the top depends on P1's hand`、P19 は `the top depends on P0's deck cells seen by its owner only` で落ちた。3つとも `436 passed; 1 failed` で、落ちたのはこのテストだけだった。P01（脇の群でない種類を一番上にする）と P02（空の捨て札にだけ一番上を置く）は、このテストが `discard_aside, the base world: kind 8 never on top` で落ちた。
- 誤って落ちる確率: 二項分布の正確な裾（未追跡の `.scratch/tools/tails.py`。対数で書いた確率関数を足した）は、5 標準偏差の外で、割合の比べが p=0.5 で 5.80e-7、p=0.25 で 6.08e-7、世界の間の差の比べ（独立な二つの二項分布の差）が 5.91e-7 と 5.52e-7 である。比べる数は 153 で、割合の比べが 9 世界 × 3 場合 × 3 種類の 81、差の比べが 8 世界 × 3 × 3 の 72 である（捨てない種類は 0 回でなければならず、偶然では落ちない）。足して押さえると 8.92e-5 になる。これは世界が独立に引くとした時の上限である。実際の世界は同じシードを使い、エンジンは捨てる札の組と `Chance` だけで一番上を引くので、世界の回数は同じになり、差の比べは落ちない。その時の上限は 9 つの数の和の 5.39e-6 である。
- 重ならない 200 のシードの範囲: テストのシードに 1,000,000 + 6,000 × i（i は 0 から 199）を足し、場合ごとに割合からの外れと世界の間の差を書き出す写し（ebc1ee5 に未追跡の `.scratch/tools/offsets.py` を当てた。判定はそのまま）を 200 回動かすと、200 回とも通った。600 の場合のどれでも、9 つの世界の回数は同じだった（世界の間の差の最大は 0）。割合からの外れは最大 3.458 標準偏差で、3 を超えたのは 600 のうち 3 だった（`.scratch/tools/zsummary.py`）。

### 検査がまだ読まないこと

二つの世界の検査が示すのは、動かした組で失敗が出なかったことだけで、漏れがないことの証明ではない。いまの読みについて分かっている穴は次のとおりである。

- 同じ手の後のフレームが覆う一番上: 表向きに捨てた札の中から選んだ一番上は読まない。後のフレームが覆うと状態にも残らないので、その選び方の誤り（P17）は、どの二つの世界の検査にも見えない。手の終わりまで残った一番上は `visible` が読むが、エンジンが見せた札を観測が写すので、選び方の誤りはそこでも見えない。守るのは区画のテストだけである（上の「一番上の選び方の見張り」）。そのテストが全部の世界で同じに保つものに依る選び方は、そのテストにも見えない。同じに保つのは、各場所の枚数、二つの捨て札の公開の一番上と見た印、手札の見た印（どの世界も印はない）、両方が見た山札の位置と、種類は決まったが誰も見ていない山札の位置と、持ち主でない方だけが見た山札の位置（どの世界にもない）、脇の群、場、Supply、廃棄置き場の中身、山札の中での位置の並び（誰も見ていない位置が下、持ち主だけが見た位置が上）、各世界で同じシードの `Chance`、動かすのが持ち主自身であること（操られたターンの動きはない）である。変えるのは一度に1か所なので、2か所の組み合わせにだけ依る選び方も見えない。
- シャッフルで分ける読み: 分けるのは捨て札に向かう札（`discard face up`、捨て札の一番上、`discard together`）の読みだけである。獲得（`gain`）の読みは分けない。ただし、捨て札への獲得の後の一番上は読み、それはシャッフルで分ける。
- `throne_worlds` の届かない所: 相手の手札を二つの世界で同じに保ち、Vassal を通した Throne Room を作らず、操られたターンには偶然でしか入らない。手札が違う時にだけ見える誤りは `two_worlds` などに任されるが、そこでは Throne Room で Bandit を使う形がまれである。植え P10（Bandit の2回目の捨ての後、隠れた手札の1枚を印なしで捨て札へ動かす）は、main の検査も頭の検査も捕まえなかった（上の「検査の何が変わったか」）。
- プレイヤーごとのログ（計画中）: 公開の順と途中の一番上を持つので、二つの世界で違ってよい。この検査の読みは観測（いまの状態について知ること）に合わせたもので、ログを方策に渡す時は、順まで比べる別の比べ方が要る。

### Python

行と合法手の印（mask）は変わらない。Python の `Game.observe` は `state.observe(viewer)` を `encode::encode` で行にし、mask はその観測の `legal()` から作る（`python/rust/lib.rs` の `observe`）。どちらも観測だけの関数で、縮めた対局の二つの世界は同じ状態に行き着く（`assert_eq!(a, b)` が通る）。直しが触るのは `engine/src/obscheck.rs` と `engine/examples/obscheck.rs` と、`engine/src/zones.rs` のテストのモジュールだけで（`git diff --name-only origin/main...HEAD`）、行と mask を作るコードには入らない。そのため Python のテストは足していない。`uv run --locked pytest -q -rs` は `95 passed` を出した（5e86e02 での1回と、頭の `ci/run.sh` の中）。

### CI

- 今の費用: main の 13d174f の CI の実行 49977669828 の `ci (engine-runs)` の記録で、観測の検査 `obscheck 500 5 1000 1 1000` の `seconds` の行は、往復が 9.76 秒と 8.54 秒、`two_worlds` が 2.86 秒、`sampled_worlds` が 2.09 秒、`hand_worlds` が 1.98 秒、`possessed_worlds` が 0.77 秒で、合わせて 26.0 秒だった。
- 1,000 組の `two_worlds` は、60,000 組に1組の形を見つけられない。60,000 組にすると、`two_worlds` だけで約 172 秒（2.86 秒の 60 倍。測っていない見積もり）で、手元の再現では 147.90 秒だった（上の 2c6bfee の1回）。同じ大きさで2つ目のシードを足すと約 26 秒増える（上の和からの見積もり）が、1,000 組のままでは見つける力はほとんど増えない。
- この単位が CI に足したもの: 単体テストの5つ（3つの縮めた対局、Vassal と Possession の組、`throne_worlds` の 1,120 組。手元で `cargo test --locked --lib throne_room_on_each_card_it_plays` は 3.65 秒）と、例の最後の `throne_worlds` の 1,000 組である。PR 26 の CI の実行 49984754027（頭 73aa272）の `ci (engine-runs)` では、`throne_worlds pairs=999 ... compared=94688 equal=94688` と `seconds 1.54` で、観測の検査の `seconds` の和は 21.27 秒だった（同じ記録の7行の和。走る機械が違うので、main の 26.0 秒とは比べない）。ほかの4つの二つの世界の検査の行は、main の CI の行と同じ数だった。
- 勧め: CI の大きさとシードは変えない。この形は、届くようにした検査と単体テストが CI で毎回通る。60,000 組の実行は、観測、区画、検査（`observe.rs`、`zones.rs`、`obscheck.rs`）を変える単位が、着地の前に、いくつかのシードで手元で動かす。

### 確かめたこと（この単位）

数はどれも1回の実行の出力である。共有の機械で、ほかの作業と同時に動かした（load average は 7 から 108 の間だった）ので、時間は参考にしない。頭 37c1139 は origin/main c4ad55e をマージした後で、その後のコミットはこの文書だけを変える。

- 検査、書式、テスト（頭 37c1139）: `cd engine && cargo clean` の後、`RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は終了コード 0、`bash ci/checks/33-engine-format.sh` は `33-engine-format: ok`。`cargo test --locked` は `test result: ok. 437 passed; 0 failed; 4 ignored` と文書テストの `2 passed` を出した（13d174f の写しでは `432 passed`。足したテストは5つ）。`./check_mutations.sh` は `mutations: 34 of 34 rejected for the stated reason` と `unit tests: 437 passed` を出した。
- 検証の実行 `cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture` は、頭でも 13d174f の写しでも `test result: ok. 24 passed` で、時間と load average の行を除いて行を並べ替えて比べると、172 行が同じだった。`turn.rs` は触っていないので、`cargo kani` は動かしていない。
- 直しを外す植え（頭 37c1139 の写し、未追跡の `scratch/fplantA` から `fplantD`、`cargo test --locked --lib` を1回ずつ）:
  - 最初の直しを外す（`step_seen` の条件の `!discarded_face_up(t)` を効かなくする）: `434 passed; 3 failed`。`the viewer can tell, the observations agree`、`P0 can tell, the observations agree`、`first_failure pair 564: the viewer can tell, the observations agree, at Treasure/0 after Throne Room/0 Card(CardId(1))`。
  - 2つ目の直しを外す（捨て札に向かう札もシャッフルで分けない）: `435 passed; 2 failed`。`seed 1: the observations differ where the viewer reads no difference` と `a discard moved after the shuffle`。
  - 3つ目の直しを外す（どの動詞もシャッフルで分ける）: `435 passed; 2 failed`。`the viewer can tell, the observations agree`（Library の引きのテスト）と `a card revealed from the deck moved after the shuffle`。
  - 観測が Bandit の表向きの捨てを覚えない（`zones.rs` の `discard_aside` から `discard_seen.add_all` を外す）: `429 passed; 8 failed`。`two_worlds` は組 28 で `the viewer can tell, the observations agree, at Action/0 after Action/0 Card(CardId(1))` を出した。読みを直した後も、表向きの捨てを覚えない観測は捕まる。
- 元のコマンドと 20 のシード（頭 37c1139 の写し、`obscheck 3000 5 60000 <シード> 1000` を 20261218 から 20261238 まで1回ずつ）: 21 のどれも終了コード 0 で、`first_failure` の行はなかった。往復の行は 42 行とも `failures=0 panics=0`、ログの再生は 42 行とも `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000` だった。20261218 は `two_worlds pairs=60000 differ_at_start=38517 depth=0 compared=8324906 equal=8324906 told_apart=58498 observations_differ=53088 forgotten=5410 counters_differ=0` と `throne_worlds pairs=59901 ... compared=5569315 equal=5569315 told_apart=58404 observations_differ=53167 forgotten=5237 counters_differ=0` で、`sampled_worlds`、`hand_worlds`、`possessed_worlds` の行は 2c6bfee の出力と同じ数だった。`two_worlds` の `compared` が 2c6bfee の 7737055 より多いのは、組 55057 が落ちなくなり、その後の組が途中で止められなくなったからである。

### 確かめたこと（2回目の直し）

PR 26 のレビューに答えた回の確かめである。数はどれも1回の実行の出力で、共有の機械で動かした（各実行の終わりの1分の load average は 5.4 から 26.2）。エンジンのコードは b9f35ec の後、`zones.rs` のテストのモジュールだけが変わった（d652a91）。検査、書式、テストの数と CI の結果は PR 26 の本文に書く。

- 60,000 組の例（b9f35ec の写し、`obscheck 3000 5 60000 <シード> 1000`、4つずつ並べて1回ずつ）: main で落ちたシード 20261218、7300001、7300002、7300006、7300010 と、誰も動かしていないシード 5511001、5511002、5511003 の8つとも終了コード 0 で、`first_failure` の行も、等しい状態の文もなかった。どれも、往復の行2つが `failures=0 panics=0`、ログの再生の行2つが `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000` で、二つの世界の検査の行は5つあった。`throne_worlds` の行は、たとえば 7300001 で `throne_worlds pairs=59908 differ_at_start=43174 depth=4930314 compared=5577631 equal=5577631 told_apart=58398 observations_differ=53169 forgotten=5229 counters_differ=0`、5511001 で `throne_worlds pairs=59908 differ_at_start=43205 depth=4938605 compared=5554972 equal=5554972 told_apart=58478 observations_differ=53333 forgotten=5145 counters_differ=0` だった。20261218 の `two_worlds` と `throne_worlds` の行は、上の 37c1139 の行と同じ数だった。
- 対局が変わらないこと（b9f35ec の写しと main c4ad55e の写し、release の例を1回ずつ、`seconds` を含む行を除いて `diff`）: `selfcheck 100000 2000 20261216 1000` は 13 行が同じ（`selfcheck agent=Uniform games=100000 steps=51544895 decisions=39472985 turns=11960754 capped=0 panics=0 census_failures=0 invariant_failures=0` など）、`batch check 220 25000 2000 10000 300 20261216` も 13 行が同じ（`lossless games=220 capped=0 own=105078 other=105078 over=440 differences=0` など）で、4つとも終了コード 0 だった。
- 植え（d652a91 の写しに1つずつ、`cargo test --locked --lib`）: P17 は `436 passed; 1 failed`（区画のテストだけ）。P02 は `433 passed; 4 failed`（区画のテスト、2つの縮めたテスト、`throne_worlds` のテスト）。最初の直しを外す植え P00 は `434 passed; 3 failed`、3つ目の直しを外す植えは `435 passed; 2 failed`（`draws_on_either_side_of_a_shuffle_into_one_hand_read_the_same` は新しい文）。P00 で Vassal と Possession のテストの操られたターンの組を先に動かすと、それも新しい文で落ちた（`P1 reads the worlds alike`）。

## Ratcatcher の単位（酒場マットの札を呼ぶこと）

ブランチ `m1/reserve-call`。PR 26 の頭（`5d42872`）から切り、PR 26 の2回目の直し（`bfd2da6`）をマージした。準備は Ratcatcher を受け入れる。規則は [adventures.md](../rules/cards/adventures.md) の「Reserve の札（共通の決まり）」と「Ratcatcher」の節にある。

### Ratcatcher の単位で決めたこと

- 呼ぶこと: 窓が酒場マットの札を選ぶと、`turn::fire` が `call` で呼ぶ。札をマットから場に、新しい場の記録を持たせて出し（`Zones::enter_play`）、その記録を「この札」にした `Me` を `Fired::me` に入れて、窓が出したトリガーを動かす。使用の数、`Played` の窓、Action の数は動かさない。記録は使用中にしないので、ほかの場の札と同じく数に落とせる。記録が取れない時は何も動かさないが、準備の固定の上限（`pinned_bound`）がそれを起こさない。
- `Step::Call` は作らずに消した。トリガーは窓から作る `Fired` を受け取り、`Fired` はフレームに持たない（B2）。計画した手順にすると、場に出した後でトリガーに `Fired` を渡す道がない。そこで、呼ぶことは `fire` の中の一続きの動きにした。`#[expect(dead_code)]` の項目は 23 から 22 になった（[play-in-place.md](play-in-place.md) の一覧）。
- 自分を動かす指示: `Step::ToTavern(me)` は `me.this` を読む。`This::InPlay(r)` なら `Move::LeavePlay(r, 酒場マット)` で、`PlayRef` は札が場を離れると世代が変わるので、場を離れた札の移動は何もしない（DA p.4 の移動阻止ルール）。種類の数で動かさないので、同じ種類の別の札（呼んで場にある札）は動かない。`This::Supply` と `This::Aside` では何もしない。区画を種類の数で持つ形を変えずに済み、変えたのは移動が読む欄だけである。
- 単位 2（Band of Misfits）に残したこと: Supply の札を置いたまま使う `Me` の `this` を `This::Supply` で作ること（そうすれば Supply の Ratcatcher の酒場への移動は上の決まりで失敗する）。ほかの自分を動かす動詞（自分の廃棄、山へ戻す、山札へ置く、脇に置く）を同じ決まりで書くこと。`EngineFrame::Resolved` の窓を `me.this` で開くこと（[play-in-place.md](play-in-place.md) の「今の宣言では表せない規則」の 4 と 5）。
- 窓の使用済みの印: 前の版の `Window::resume` は、源の札が手札か場にあれば印を付けた。酒場の札を手札に同じ種類があるまま呼ぶと印が付き、相手に見える窓の欄が手札の中身を示した。今は、窓が出したトリガーの区画が酒場マットでない時だけ印を付ける。基本セットの源（手札の Moat）の印は前と同じである。
- 準備の上限: Ratcatcher の `RUNS` の行は `plan` 3（引く、+1 Action、酒場へ）と `starts` 1（呼んだ後の廃棄の決定。答えると廃棄の手順、その後に廃棄の窓が、一度に1つずつ立つ）。`pins` は 0（呼んだ札の記録は使用中でなく、何も残さない）。Ratcatcher だけの王国の `stack_bound` は 6 である（テスト `the_stack_bound_follows_the_deepest_kind`）。
- 検査の組: `selfcheck::KINGDOM_CARDS` の最後に Ratcatcher を足した（30 種）。札を並びの最後に足すので、`selfcheck::pool(n)` は短い組（基本セットの 26 種、Ratcatcher の前の 29 種）を、その時の並びのまま出す。各例（`selfcheck`、`obscheck`、`batch`）の組の引数は 26、29、30 を取り、既定は 30 になった（上の節の「26 か 29、既定は 29」はその時のもの。Band of Misfits の単位で 31 を足し、既定は 31 になった）。自己検査は Reserve の札が使われた時だけ行 `reserve` を出す（使った対局、呼んだ対局、呼んだ回数、2枚を呼んだターン、Possession のターンの呼び出し、手札が空の呼び出し、Throne Room で使った回数）。
- 照合（`verify_turns::natural`）: 照合の対局の王国も 30 種から選ぶ。Ratcatcher を呼ぶと、ターンの始めの手札が1枚減る。`Spec::start_hand` に、手札がある時の呼び出しの数を引く項を足した（`Spec::trashes`）。比べる時点を「ターンの始めの窓でない最初の決定」から「Start のフェイズでない最初の決定」に替えた（廃棄の決定は Start のフェイズの中で尋ねる）。Ratcatcher のない対局では、どちらも同じ時点である。`NATURAL_POOL` で組を選べ、新しい数え `start_trashes` を出す。組に Ratcatcher がある時、全部の実行も、CI が動かす小さい実行も、`start_trashes` が 0 でないことを求める（小さい実行は PR 27 の2回目の直しから）。

### Ratcatcher の単位で確かめたこと

数はどれも1回の実行の出力である。共有の機械で、ほかの作業と同時に動かした（各実行の始めと終わりの1分の load average は 7.1 から 28.0）ので、時間は参考にしない。比べた前の頭は `5d42872` で、そのエンジンは main `c4ad55e` と `obscheck` の2つのファイルだけが違う（`git diff --stat c4ad55e 5d42872 -- engine python ci data`）。

- テスト: `cd engine && cargo test --locked` は `455 passed; 0 failed; 4 ignored`（`5d42872` の写しは `437 passed`）。足したのは Ratcatcher のカードのテスト 15、自己検査の Reserve の数え 2、準備の呼び出しの深さ 1 である。`./check_mutations.sh` は `mutations: 38 of 38 rejected for the stated reason`（足した 4 つは `self_move_this_unhandled` と `call_zone_unhandled` が `error[E0004]`、`card_reaims_its_self_move` が `error[E0451]`、`card_calls_a_card` が `error[E0603]`）。
- 植えた誤り（未追跡の `scratch/plants/plants.py`、植えを1つずつ入れて `cargo test --locked --lib` を Ratcatcher、カード、準備、自己検査の Reserve、照合のテストに絞って動かし、戻した）: 19 の植えのどれも1つ以上のテストを落とした。自分の移動が同じ種類の別の札を動かす（`throne_room_moves_its_ratcatcher_to_the_mat_once_and_never_the_called_copy`）、呼んだ札がマットに残る（11 落ちた）、呼んだ札が Clean-up で残る（5）、マットの札を Clean-up で捨てる（15）、マットの札を終わりに数えない（`a_ratcatcher_on_the_mat_counts_among_its_owner_s_cards_at_the_end`）、マットに札がなくても呼べる（14）、操る人のマットを読む（3）、呼ぶと Action を使う（3）、呼ぶと使用に数える（3）、廃棄した札を相手に見せない（`the_card_trashed_is_shown_to_the_other_player`）、2枚目を同じ窓で呼べない（3）、窓の印を手札で決める（`calling_with_a_copy_in_hand_or_none_looks_the_same_to_the_other_player`）、Throne Room が札の去った後も残る（16）、手札が空なら呼べない（2）、保留効果を呼ぶより先にする（`with_caravan_s_draw_waiting_the_player_orders_the_call_and_the_draw`）、Possession のターンの廃棄を脇に置かない（7）、呼んでも廃棄しない（8）、照合の `Spec` が廃棄を引かない（`the_turn_sequence_holds_in_natural_games`）、自己検査が Possession のターンの呼び出しを数えない（`the_reserve_counters_count_each_case_from_the_choices`）。
- 自己検査（30 種）: `selfcheck 100000 2000 20261216 1000` は終了コード 0 で、`selfcheck agent=Uniform games=100000 steps=52617809 ... panics=0 census_failures=0 invariant_failures=0` と `reserve played_games=33566 called_games=33536 calls=394043 turns_with_two_calls=31396 possessed_calls=7 empty_hand_calls=4 throne_room_plays=2365`、`selfcheck agent=Greedy games=100000 steps=39938477 ... panics=0 census_failures=0 invariant_failures=0` と `reserve played_games=29754 called_games=29329 calls=228663 turns_with_two_calls=22476 possessed_calls=1471 empty_hand_calls=47 throne_room_plays=3714`、`replay games=2000 replays_equal=2000 copies_independent=2000` を出した。
- Ratcatcher のない王国の対局が変わらないこと: 同じコマンドを 29 種の組で、`5d42872` の写し（既定の組）とこの頭（最後の引数 29）で動かし、`seconds` と load average の行を除いて `diff` した。`selfcheck 20000 1000 1 1000`、`batch check 5 2000 200 200 20 1`、`batch check 220 25000 2000 10000 300 20261216` の出力は、どれも 14 行（終了コードの行を含む）が同じだった。
- 観測の検査（30 種、マージした頭 `f8e8a0f`）: `obscheck 3000 5 60000 <シード> 1000` を、誰も動かしていないシード 20261701 から 20261705 で1回ずつ動かした。5つとも終了コード 0 で `first_failure` の行はなく、往復の行は 10 行とも `failures=0 panics=0`、再生は 10 行とも `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000`、5 つの二つの世界の検査はどのシードでも `compared` と `equal` が等しく `counters_differ=0` だった。`throne_worlds` で Throne Room が Ratcatcher を使った回数（見る側が使う/相手が使う）は 1685/1116、1679/1129、1726/1124、1655/1129、1707/1122 である。
- まとめて進める環境（30 種）: `batch check 5 2000 200 200 20 1` と `batch check 220 25000 2000 10000 300 20261216` は終了コード 0。`batch layout` の出力は `5d42872` の写しと同じで、`encode::VERSION` は 1 のまま（`encode.rs` は変えていない）。
- 検証のスキル: `cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture` は `24 passed`。探索の 55 行（`keys=`、`longest_queue`、性質ごとの `checked=` と `violations=` を含む行）は `5d42872` の写しと同じだった。照合の全部の実行は 30 種で `games=40000 ... wrong=0` と `start_trashes=118888` を出した。`NATURAL_POOL=29` の照合の 24 行は、`start_trashes` の欄を除いて `5d42872` の写しと同じだった。`cargo kani` は `Complete - 2 successfully verified harnesses, 0 failures, 2 total.`（`take` 50.9 秒、`end_turn` 12.0 秒）。
- Python: `bash ci/checks/40-python.sh` は `96 passed` と `40-python: ok`。新しいテスト `test_reserve.py` は、シード 1 の 8 ターン目に持ち主のターンの呼び出しの決定に、シード 2 の 86 ターン目に Possession のターンの呼び出しの決定に届き、両方のプレイヤーの行で酒場マットの欄が 0 でない。
- 速さ（参考）: 29 種の `selfcheck 20000 1000 1 1000` の Uniform は、`5d42872` の写しで 10,323,454 回を 40.45 秒（load average 7.47 から 7.12）、この頭で 38.78 秒（16.33 から 12.07）だった。30 種の 100,000 局の Uniform は 52,617,809 回を 197.62 秒（16.33 から 17.52）。

### PR 27 のレビューの後で直したこと

- ゲームの終わりの数え方: レビューは、プレイヤーの札（`Zones::owned`）が酒場マットを2回数える植え（r07）を、どのテストも照合も自己検査も通すと示した。Gardens のテストは 9 枚とマットの 1 枚で、10 枚と 11 枚はどちらも 1 点である。自己検査の得点の数え直し（`recount`）も `owned` を読むので、得点と一緒にずれる。`ratcatcher.rs` に、8 枚とマットの 1 枚で 9 枚、0 点になり、2回数えると 1 点、数え落とすと 8 枚になるテスト `a_ratcatcher_on_the_mat_is_counted_once_at_the_end` を足した。自己検査の終わりの確かめ（`check_end`）には、両方のプレイヤーの `owned` の枚数と Supply と廃棄置き場の枚数の和が census の枚数と等しいことを足した。census は区画を `owned` と別に読むので、`owned` がある区画を2回数えても数え落としても和がずれる。長く脇に置く記録は、今はどれも持ち主がある（`Move::Inherit`）ので `owned` に入る。持ち主のない記録を作る札が入る時は、この和も直す。`selfcheck 5000 200 9100777 1000` は、植えのない頭で両方のエージェントとも `invariant_failures=0`、r07 で `792` と `711`（最初の例 `the players own 79 cards, the Supply holds 151 and the trash 41, the census 270`）、マットを数え落とす植えでも `792` と `711` を出した。足す前の確かめでは、2つの植えとも `0` と `0` だった（未追跡の `.scratch/scplants.py`、植えを1つずつ入れて release でビルドして動かし、戻した）。2つの植えでは、CI が動かす `selfcheck_runs_clean_for_both_agents` と `the_printed_reserve_line_carries_each_counter_under_its_own_name` も落ちる。
- 照合の始めの廃棄の項: 組んだ3つの場合と植えを [formal-verification.md](formal-verification.md) の「手札が外れる場合の表」に足した。
- 2回目のレビューの後: 和の比べだけを確かめるテスト `the_end_check_reports_a_card_only_the_census_counts` を足した。Supply の Silver を持ち主のない長く脇に置く記録に移す（テストだけの `Zones::keep_aside_unowned`）と、census は準備の合計のままで `check_end` が和のずれを報告し、`!=` を `>` にした植えではこのテストが落ちる（逆向きの `<` を落とす状態は、`owned` か census に誤りがなければ作れない）。比べるのは枚数の合計なので、札が違う区画にあることや、ある種類を別の種類として数える誤りは、この比べには見えない。

## Band of Misfits の単位（置いたまま使うこと）

ブランチ `m1/band-of-misfits`。`origin/main` の `185acd3` から切った。準備は Band of Misfits を受け入れる。規則は [dark_ages.md](../rules/cards/dark_ages.md) の Band of Misfits の節、手順とテストの表は [play-in-place.md](play-in-place.md) の「コードがすべきこと」の単位 2 の行にある。

### Band of Misfits の単位で決めたこと

- 置いたまま使う手順: `Step::PlaySupply { card, me }` は、`me`（場の Band of Misfits）の `host` をそのまま持ち、`this` を `This::Supply(card)`、`card` を Supply の札にした `Me` を作り、手札から使う使用と同じ `plan_play` に渡す。使用は Supply の札の種類で `Turn::played` に1つ数え、Band of Misfits の使用は別に1つ数える。Supply の札は動かない。Way の決定は `plan_play` の中で出るので、Way の札が入る単位 5 では、置いたまま使う使用にも同じ所で出る。
- 使用の名指し方: `Played` の窓は、`me.this` が `This::InPlay(r)` なら今までどおり `About::Play(r)`、置いたまま使う使用なら新しい `About::InPlace(種類)` で開く。窓が作る `Fired::play` は `PlayId { owner, card, host: None }` で、`PlayId::host` を `Option<PlayRef>` にした。「使った時」の効果は Supply の札の種類を読み、Band of Misfits を読まない。場の記録がないことは `host` が空であることで表し、カードは `PlayId::host` を読めない（`check_mutations.sh` の `card_reads_a_play_s_record`）。`Step::Replay` の `target` も `Option<PlayRef>` にした（Royal Carriage の単位 3 は、空の時に何もしない形で書いた）。採らなかった形: (1) `PlayId::host` に Band of Misfits の記録を入れる。`Me::host` と同じ意味になるが、使い直しの的が Band of Misfits になり、場にない使用を場の使用と区別できない。(2) `About::Play` に種類を足す。窓の欄が1バイト増え、`Attack` の窓まで形が変わる。(3) `About` に `Me` を持たせる。`Me` は 6 バイトで、フレームの 16 バイトの上限（`FRAME_MAX`）に収まらない。`PlayRef` と場の記録の表は変えていない。
- `ActionResolved` の窓: `EngineFrame::Resolved` は `me.this` が `This::InPlay(r)` で、`r` がまだ場にある Action の時だけ窓を開く。置いたまま使う使用には開かないので、Royal Carriage は Supply の札に呼べず、内側の使用の終わりに Band of Misfits へ早く呼ぶこともできない（AD p.14、BM場外）。Band of Misfits の使用の終わりには、今までどおり開く。`NextPlay` も `me.this` を読む。場の記録の使用は、使い直しの種類を記録から取り、最後に記録の使用中の印を外す。置いたまま使う使用は種類を `This::Supply` から取り、使用中の印に触れない（印は外側の Band of Misfits の使用のもので、まだ終わっていない）。単位 1 のレビューが測った「`NextPlay` が使い直しの種類を `me.host` の記録から取る」所はこれで直った。
- Attack の窓: 置いたまま使う Attack（Supply の Militia）の `AttackPlayed` の窓は `About::Play(me.host)` のままで、誰が影響を受けないかの印は Band of Misfits の記録に付く。印は使用ごとに消す（`plan_play` の `clear_unaffected`）ので、Throne Room で2回使っても混ざらない。
- 自分を動かす指示: `Plan` の手順で `Me` を受け取り「この札」を動かすのは `to_tavern` だけである（`grep -n 'fn [a-z_]*(&mut self, [a-z]*: Me' engine/src/card.rs` は `to_tavern`、`hex_others`、`hold_until_next_turn`、`play_aside`、`become_card` を出し、動かすのは `to_tavern` だけ）。ほかの移動は種類と区画で札を名指すが、受け入れる札のカードのコードで `Loc::InPlay` を名指す所はない（テストを除いて検索して 0 件）。`Step::ToTavern` は単位 1 から `me.this` を読み、`This::Supply` では何もしない。
- 選べる札: `Choose::allows` は関数 `eligible` を呼ぶ。Action で、Command でも Duration でもなく（E25表）、コストが全部の部分で小さい（Q-0008）。Supply の札の種別とコストは `types_of` と `cost_of` で読む。Inheritance を買った人のターンの Estate は Command なので選べない。
- Q-0020（ユーザーの答え B、2026-12-17）: 決める所は `Plan::play` の1つの `match` である。使う札（`by`）が場の記録なら、今までどおり使った札の `keeps` に入り、2回目からの使用も後のターンのものを残す。使う札が置いたまま使われた札（Supply の Throne Room）なら、`keeps` に何も足さず、`Step::Play::repeats_last` を偽にする。偽の時、2回目からの使用の `EngineFrame::Playing::lasts` が偽になり、フックが書いた後のターンのための項目（`next_turn` の保留効果と、場に残すだけの項目）を、その場で落とす（`Steps::drop_lasting`）。このターンのための項目（Merchant のような）は残す。Band of Misfits は `keeps` に入らないので、Clean-up で場を離れる。限界: 落とすのは、フックが直接書いた項目だけである。続き（`then`、決定の答え）から後のターンの項目を書く Duration は、受け入れる札にない。そうした札が入る単位は、`lasts` を続きまで運ぶか、保留効果の項目に印を付ける。また、手札の Throne Room が場を離れた後の使い直しの分を落とすこと（2025 年の規則の残りの場合）は、そうできる札が受け入れる札にないので作っていない。
- 準備の上限: `RUNS` の行は `plan` 1（選ぶ決定）、`cont` 1（答えの手順）、`pins` 1、新しい列 `in_place`。Band of Misfits は何も `keeps` しないので、使用中の間だけ自分を固定する（Vassal と同じ 1）。`in_place` の札の1枚は、入れ子の使用の鎖で2段になる（自分と、置いたまま使う使用。同じ Supply の Throne Room は鎖の中で何度も使える）。`card_players` はそれを2倍に数える。Band of Misfits だけの王国の `stack_bound` は 25（`the_stack_bound_follows_the_deepest_kind`）、`pinned_bound` は 11。受け入れる 31 種で固定の上限が最も大きい王国（Throne Room、Vassal、Caravan、Outpost、Band of Misfits）は 61 で、64 より小さい（`each_copy_pins_the_records_of_its_row`）。Q-0020 を A にすると、Band of Misfits は Throne Room と同じ木の節になり `pins` 2 が要り、その王国は 71 で 64 を超える（この単位の作業中に式で数えた。答え B で起きなくなった）。
- 検査の組: `selfcheck::KINGDOM_CARDS` の最後に Band of Misfits を足した（31 種）。`selfcheck::pool(30)` は Band of Misfits の前の並びを出す。自己検査は、Band of Misfits の選んだ札の使用を、選んだ札の1回の使用として数える（`plays_of`）。選べる山が1つだけの時は、実行のループが自分で答え、決定を返さない（`auto_single`）。この単位の最初の 100,000 局の実行（シード 20261216）は、その使用を数えずに `invariant_failures=32`（Uniform）と `98`（Greedy）を出した（最初の例 `game 266: Remodel played 1 times, counted 0`）。そこで、測る `Steps` が、ループが自分で答えた決定と答えを記録し（`Steps::take_auto`。測らない時は何も記録せず、対局は変わらない）、自己検査がそれも数えるようにした（テスト `a_choice_the_run_loop_makes_itself_is_counted`）。行 `misfits` の数も、ループが自分で答えた選択を数える（記録に、その時のターンの種類と、選択を問うた札の使用を足した。`Auto`。テスト `the_misfits_counters_count_a_choice_the_run_loop_makes_itself`）。Band of Misfits が使われた時だけ行 `misfits` を出す（使った対局、Supply の Throne Room と Ratcatcher を選んだ回数、Throne Room が手札の Band of Misfits を使った回数、Supply の Throne Room が手札の Duration を使った回数、Possession のターンの選択）。
- 照合（`verify_turns::natural`）: 照合の対局も 31 種から選ぶ。初めの実行は、答え B のエンジンが Supply の Throne Room の2回目の Caravan の使用で引かないので、照合の `Spec` が数える次のターンの手札と 10 回食い違った（`wrong=10`、最初の例は game 13359）。照合の `Tracker` に、Band of Misfits の選んだ札（Supply の Throne Room なら、場にない Throne Room の1回の問い）と、Supply の Throne Room が2回使う Caravan の2回目の引きを失うこと（Q-0020 の答え B と E25持続 の読み）を足した。あわせて、実行のループが自分で答えた決定も `Tracker` に渡す（`Steps::take_auto`）。選べる山が1つの時の Band of Misfits の選択は決定として返らないためである。
- 組に左右されるテスト: `batch.rs` の2つのテストは、乱数で選ぶ王国の標本の性質を確かめる。31 種では、`every_row_is_the_deciding_player_s_observation_and_done_rows_carry_results` の終わった対局が 4（求めは 5 以上）になったので、1行の手数を 400 から 500 にした（終わった対局 13、食い違い 0）。`the_kinds_include_a_kind_the_viewer_can_only_count_as_unknown` が探す場合はまれなので、31 種の全部の組のまま、局数を 40 から 80 にした（最初の直しで30 種の組に留めたのは、検査を狭めて通すことだったので、やめた）。


### Band of Misfits の単位で確かめたこと

数はどれも1回の実行の出力である。共有の機械で、ほかの作業と同時に動かしたので、時間は参考にしない。比べた main は `185acd3` である。

- テスト: `bash ci/run.sh`（最初の直しの後、main の `ee6d950` を併せた頭。`CHECK_THREADS=12`、146 秒、`9 check(s), 0 failed`）の `cargo test --locked` は `492 passed; 0 failed; 4 ignored` と doc テストの `2 passed`。`check_mutations.sh` は `mutations: 47 of 47 rejected for the stated reason`（単位の 43 に main が足した 4 を加えた。単位が足した 5 つ: `in_place_window_unhandled`、`in_place_keeper_unhandled`、`in_place_play_end_unhandled`、`in_place_fired_unhandled` が `error[E0004]`、`card_reads_a_play_s_record` が `error[E0616]`）。Python は `97 passed`。
- 組んだテストと植え: `band_of_misfits.rs` の 16、`turn.rs` の `the_inner_play_opens_its_played_window_only`、`setup.rs` の `a_chain_of_supply_throne_rooms_and_band_of_misfits_stays_within_the_bounds`、`selfcheck.rs` の2つ。植えを1つずつ入れて、これらのテストと自己検査の短い実行を動かし、戻した（未追跡の `.scratch/plants.py`）。15 の植えのどれも1つ以上を落とした: Supply の札を動かす（7 落ちた）、内側の使用を数えない（6）、Band of Misfits として数える（6）、内側の使用に `ActionResolved` の窓を開く（1）、Throne Room の2回目の Band of Misfits を使わない（4）、Duration を選べる（7）、「小さい」を「以下」にする（6）、Duration でない札の後も残る（6）、Caravan と一緒に残る（1）、次のターンに2枚引く（1）、呼んだ Ratcatcher を酒場へ動かす（1）、`in_place` を1段に数える（2）、自己検査の数えで Supply の Throne Room を区別しない（1）、自己検査が Band of Misfits の選択を数えない（1）、ループが自分で答えた選択を数えない（1）。Throne Room の2回目が1回目の答えを使い回す植えは、選択の答えを覚える所がエンジンにないので作れなかった。
- 全部の探索: `cargo test --locked --lib explore_the_play_in_place -- --nocapture` は `hands=56 nodes=104609 band_of_misfits_choices=2280 next_turns=37256 game_ends=996` で通った（状態を併せない木の歩き）。Supply の札を動かす植えと Duration を選べる植えで落ちる。
- 自己検査（31 種）: `selfcheck 100000 2000 20261216 1000` は終了コード 0 で、`selfcheck agent=Uniform games=100000 ... panics=0 census_failures=0 invariant_failures=0` と `misfits played_games=9504 supply_throne_rooms=1777 supply_ratcatchers=1439 throne_room_plays=166 supply_throne_room_durations=15 possessed_choices=0`、`selfcheck agent=Greedy games=100000 ... panics=0 census_failures=0 invariant_failures=0` と `misfits played_games=24393 supply_throne_rooms=9971 supply_ratcatchers=10075 throne_room_plays=2102 supply_throne_room_durations=153 possessed_choices=861`、`replay games=2000 replays_equal=2000 copies_independent=2000` を出した。Uniform の `possessed_choices=0` の場合は、組んだテスト `in_a_possessed_turn_the_possessor_chooses_the_pile_and_gains_what_it_gains` と `the_misfits_counters_count_each_case_from_the_choices` が確かめる。
- Band of Misfits のない王国の対局が変わらないこと: 同じコマンドを、この頭は組 30、main の写しは既定（30）で動かし、`seconds` の行を除いて `diff` した。`selfcheck 20000 1000 1 1000`（19 行）、`batch check 5 2000 200 200 20 1`（23 行）、`batch check 220 25000 2000 10000 300 20261216`（23 行）、`obscheck 500 5 1000 1 1000`（46 行）、`batch layout`（27 行）は全部同じだった。照合の `NATURAL_POOL=30` の 13 行（`natural full` の行、`seconds` を除く）も main と同じだった。
- 観測の検査（31 種）: `obscheck 3000 5 60000 <シード> 1000` を、シード 20261201、20261216（前に動かした）、20261801、20261802、20261803（誰も動かしていない）で1回ずつ動かした。5つとも終了コード 0 で `first_failure` の行はなく、往復の行は 10 行とも `failures=0 panics=0`、再生は 10 行とも `replays=3000 equal=3000 partial_replays=3000 partial_equal=3000`、5 つの二つの世界の検査はどのシードでも `compared` と `equal` が等しく `counters_differ=0` だった。`throne_worlds` で Throne Room が Band of Misfits を使った回数（見る側が使う/相手が使う）は 1172/1010、1193/1013、1155/1013、1183/1032、1192/1020 である。
- まとめて進める環境（31 種）: `batch check 5 2000 200 200 20 1` と `batch check 220 25000 2000 10000 300 20261216` は終了コード 0（大きい方は `lossless ... differences=0`、`equivalence games=10000 equal=10000` を2つ、`reproducible ... games_equal=300`）。`batch layout` の出力は main と同じで、`encode::VERSION` は 1 のまま。
- 検証のスキル: `cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture` は `28 passed`（最初の直しの後の頭。初めは 27）。探索の 55 行（`keys=`、`longest_queue`、`checked=` を含む行）は main と同じだった。照合の全部の実行は 31 種で `games=40000 ... wrong=0`。照合を直す前は `wrong=10`、直した後に「次のターンに2枚引く」植えを入れると `wrong=11` だった。`cargo kani` は `Complete - 2 successfully verified harnesses, 0 failures, 2 total.`。スキルの文書（`.claude/skills/verify-turn-sequence/SKILL.md`）の同期のコミットと範囲（30 種）は、最初のレビューの後に直した（下の「最初の直し」）。

### Band of Misfits の単位の最初の直し

最初のレビュー（PR 28）の求めに応えた。数はどれも1回の実行の出力で、共有の機械で動かした。

- main（`ee6d950`、検査を複数のスレッドで動かす）を併せた。集計の `absorb` は全部の項目を取り出すので、`Report` に足した `misfits` の合流が書かれていないとコンパイルが通らない（`Misfits::absorb_report`、数は和）。テスト `the_misfits_counters_on_several_threads_are_the_one_thread_s` が、各数が2以上になる王国の組で、スレッド数 2、3、7 の報告と1スレッドの報告が同じことを求める。植え（`supply_throne_room_durations` を足さない）でこのテストが落ちた（`selfcheck.rs` の「2 threads」の行、左 `supply_throne_room_durations: 0`、右 `7`）。`games_on_several_threads_report_what_one_thread_reports` はこの植えでは落ちず、通った。main のそのテストの植えの検査は、31 種の組では 1 枚でも廃棄すると 23 局のうち 22 局が落ち、一部だけが落ちることを 1 局が支える形になった。「10 枚を超えて廃棄」（11 枚以上）に変えて、23 局のうち 11 局が落ち 12 局が通る（テストが 5 局以上ずつを求める）。このテストが落とすのは、`par::map` の並べ替えを消した植え（5 回の実行のどれでも）と、`Maxima.deck` を後の値で合流する植えである。`Maxima.stack` を後の値で合流する植えは、このテストでは通る。そこで `Maxima::absorb` の単体テスト `the_maxima_merge_keeps_the_larger_value_of_every_field` を足した。全項目に値を書いて組み立てるので、項目を足すとここも書くまでコンパイルが通らない。`stack`、`records`、`deck` のどれを後の値にしても落ちる。
- `misfits` の数は、実行のループが自分で答えた選択も数える。`Steps::take_auto` が返す `Auto` に、その時のターンの種類と、選択を問うた札の使用（`State::deciding_play`）を足した。テスト `the_misfits_counters_count_a_choice_the_run_loop_makes_itself`（植え: 数えない、で落ちる。`returned 31, counted 31, played 144`）。
- Supply の Throne Room の2回目の使用が、そのターンのための項目を残すこと: `a_supply_throne_room_s_second_merchant_play_keeps_its_bonus_for_this_turn`（Merchant の2回の使用で Silver が 4 コイン）。植え（`drop_lasting` が全部の項目を落とす）で `left: 3 right: 4`。
- 内側の使用が主の札の記録の使用中の印を消さないこと: `an_inner_play_leaves_its_host_s_record_busy`（`turn.rs`）。今ある札で届く道がある。1枚目の Band of Misfits が Supply の Throne Room を使い、それが手札の2枚目の Band of Misfits を2回使う。Supply の Throne Room は場にないので、2枚目を何も `keeps` しない。テストはこの道を辿り、2枚目の選択の2か所と内側の Workshop の決定で、記録の数 `records()`（生きている記録の数、そのうち今は数に直せない数）が `(2, 2)` であることを見る。植え（`This::Supply(_) => s.zones.set_busy(me.host, false)`）で2回目の選択の所が `left: (2, 1) right: (2, 2)`（`turn.rs:2905`）。前は `Step::Play` を直接積んだ組み立てのテストだったが、同じ印を見て同じ植えで落ちるので、実際の札のこのテストに置き換えた。入れ替わりが起きるのは記録が 64 になった時だけで、手では届かない。Royal Carriage の再使用は、まだない札なので試していない。
- `NextPlay` の `This::Supply(_)` で、残りの使用がある腕は `unreachable!` にした。削除せずそうしたのは、単位 4（Overlord）か Royal Carriage の単位が置いたまま使う札の繰り返しを足した時、黙って飛ばすより、止まって気づかせるためである。
- `batch.rs` の `the_kinds_include_a_kind_the_viewer_can_only_count_as_unknown` は、31 種の全部の組に戻し、局数を 40 から 80 にした（80 局で通った）。
- 照合に、Band of Misfits、Supply の Throne Room、Caravan 2回の場合を、`scripted` のテストとして足した（`a_supply_throne_room_s_second_caravan_play_owes_no_draw`、CI の小さい実行が動かす）。レビューの2つの植え（古い `Tracker`、2回目の Caravan の引きを残す `Tracker`）で、どちらも `differences from the documents` で落ちる。
- 照合の全部の実行（31 種）は `natural full both agents: games=40000 ... wrong=0`、`start_hands_unseen=15`、`28 passed`、38.7 秒（`CARGO_BUILD_JOBS=12`、負荷の関門は `THREADS=9`）。`cargo kani` は `Complete - 2 successfully verified harnesses, 0 failures, 2 total.`（50 秒）。
- 併せた後に、この単位の対局が変わらないこと: `selfcheck 20000 1000 1 1000` を `CHECK_THREADS=1`（53 秒）と `CHECK_THREADS=9`（6.8 秒）で動かし、`seconds` の行を除いて同じ出力（17 行）だった。
- 検証のスキルの文書（同期のコミット、範囲の 31 種、`start_hands_unseen`）と `docs/design/formal-verification.md`（96、365、391 行目の 30 種）を直した。`docs/rules/open-questions.md` には 2026-12-17 の残りの答えを書いた。`docs/design/play-in-place.md` の Q-0019 の2か所は、ユーザーの答え A として書き直した。

## Overlord と Debt の単位

ブランチ `m1/overlord-debt`。`origin/main` の `f01d634` から切った。準備は Overlord を受け入れる。規則は [empires.md](../rules/cards/empires.md)、手順の表は [play-in-place.md](play-in-place.md) の「コードがすべきこと」の単位 4 の行にある。

### Debt を返せる決定（モデル）

Debt の返済は、1つの関数 `turn::offers_debt(state, subject)` が決める。読むのは、決定の主（`subject`、その決定が誰のためのものか）、手番のプレイヤー、そのプレイヤーの Debt、そのターンのコインだけである。カードのコードは何もしない。決定の合法手は `Frame::legal`（`frame.rs` の `impl Paused for Frame`）が作る。決定自身の合法手を並べた後で、自身の合法手が1つ以上あり、`offers_debt` が真なら、最後に `Choice::PAY_DEBT` を足す。`Frame::answer` は、その手を受けると 1 コインと Debt 1つを減らし（`turn::pay_off_debt`）、Buy を使わず、同じフレームを積みに戻す（`Answered::Stays`）。同じ決定がもう一度尋ねられる。

| 決定の種類 | 決定の主 | 返す手が出るか |
|---|---|---|
| Action フェイズ、財宝、購入、Night のフェイズの決定（`Asker::Turn(phase)`、step 0） | 手番のプレイヤー | 出る（Debt が 1 以上、コインが 1 以上の時） |
| 手番のプレイヤーへの窓（Royal Carriage を呼ぶ窓、ターンの始めの Ratcatcher の窓。`Asker::Turn(_)`、step 1） | 手番のプレイヤー | 出る（同じ条件） |
| 手番のプレイヤーのカードの決定（Workshop の獲得、Overlord と Band of Misfits の選択、Throne Room の選択など） | 手番のプレイヤー | 出る（同じ条件） |
| 相手のプレイヤーの決定（Militia で捨てる、Moat を見せる、Bureaucrat で置く） | 相手 | 出ない。相手のターンでないので、相手の Debt も手番のプレイヤーの Debt も返せない |
| Possession のターンの、操られた人の決定（操る人が答える） | 操られた人（手番のプレイヤー） | 出る。返すのは操られた人の Debt で、使うのはそのターンのコインである |
| 自身の合法手がない決定（選べる山のない Overlord の選択など） | だれでも | 出ない。決定にならずに効果が終わる（返す手だけの決定を作らない） |

- 数え方: 返す手は、その決定の合法手の最後に1つだけ足す。カードとフェイズの決定自身のモードは 0 から 6 で（`modes!` の検査。財宝の決定の「全部出す」はモード 0）、モード 7 を使わない。テスト `the_last_mode_means_paying_off_debt_at_every_decision_kind`（`selfcheck.rs`）が、両方の手の対局で返る全部の決定（29 の種類）を、そのままの状態と手番のプレイヤーに Debt 1 とコイン 1 以上を与えた状態で歩き、返す手が `offers_debt` の通りにちょうど1回出ることを確かめる。決定自身の答えがモード 7 を使えば、2回出るか、出ないはずの所で出て落ちる。
- 採らなかった形: (1) `BuyAnswer::PayDebt` のように、決定の答えの型ごとに返す手を足す。Q-0021 の答え B では全部の決定が要るので、全部の答えの型とカードに同じ枝が要る。(2) 返す手に新しい番号を足す（行動空間 793）。行動空間の形が変わる。今の番号 0（`PAY_DEBT_MODE`）は、財宝の決定の「全部出す」（モード 0）と Sentry の「廃棄する」（モード 0）とぶつかる。統括の判断で、モード 7 を取り置いた。
- `Rules::auto_single` と A1: 返す手が出る決定は合法手が2つ以上なので、実行のループは自分で答えず、呼び出し側に返す。決定自身の答えが1つしかなくても返す。返した後で Debt かコインが 0 になり、決定自身の答えが1つだけになれば、ループはそれを自分で答える。A1 の決まり（ターンの最初の決定を返す）は変わらない。返す手は決定を増やすだけで、どのターンにも Action フェイズの決定がある性質は変わらないので、`step` は2ターン以内に戻る。
- 買うこと: コストの Debt の部分は、そのターンの操る人（`Turn::controller`、ふだんは手番のプレイヤー）の Debt になる。コインと Potion の部分は今までどおり払う。手番のプレイヤーが Debt を持つ間、購入の決定は札も Event も出さない（Stop と返す手だけ）。Debt を持ったままターンを終えてよい。
- Possession: 支配ターンに得たトークンのうち、Debt だけを操る人が得る（Possession のページ、Dominion-Empires-Rules p.4 の Possession の注）。支配ターンに操られた人が持つ Debt は手番のプレイヤーの Debt なので購入を止め、そのターンのコインで返せる（Possession のページの戦略の節が、支配ターンに Debt を抱えていると返さない限り買えないと書く。返すのが誰の決定かを直接書いた文はないので、この部分は読みである。下の「読み」）。操る人自身の Debt は、自分のターンでないので返せない。テスト `in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt`。
- Possession の読み（買った後）: 支配ターンに買った札の Debt は操る人が受け取るので、操られた人は（前から Debt を持たなければ）Debt を持たないままで、そのターンにもう一度買える。購入を止めるのは手番のプレイヤー（操られた人）の Debt である（`BuyAnswer`、`turn.rs` の `s.tokens[t.player]`）。直接書いた出典はないので読みである。テスト `in_a_possessed_turn_the_possessed_player_buys_again_after_buying_debt`。
- 返す機会のない所: 返す手は、決定自身の答えがある決定の時にしか出ない。1枚のカードがコインを与え、間に決定を挟まずに同じカードの後の指示でそれを減らす形（2026-12-17 のユーザーの回答の例の形）には、この設計は返す機会を作らない。受け入れた札にこの形のものはない。この形の最初の札を受け入れる単位は、2つの指示の間に自身の答え（たとえば「続ける」）を持つ決定を置き、`offers_debt` がそこで返す手を足せるようにしなければならない。返す手だけの決定は作らない（何も選ばない効果を決定にしない）ので、その決定はただでは生まれない。Q-0021 のこの読みは [open-questions.md](../rules/open-questions.md) に回答と分けて書いた。

### Overlord と、消した「なる」形

- Overlord は `Plan::play_supply` を使う。`Choose::allows` は関数 `eligible`（Action で、Command でも Duration でもなく、コストが全部の部分で 5 コイン以下）。手順、使用の名指し方、`ActionResolved` の窓、自分を動かす指示が失敗することは、Band of Misfits の単位で作ったものをそのまま使う。Throne Room と Royal Carriage で使い直すと、使い直すたびに `Choose` が尋ねる。
- 消したもの: `Step::Become`、`Plan::become_card`、`State::acting_as`、`Zones::act_as`、`Played::acts_as`（とその読み手 `Played::acts_as()`）、`Zones::pinned` の「別の札として振る舞う記録」の項、`frame.rs` の届かない欄の `Become`。これらを使うものは残っていない（`rg 'acts_as|act_as|acting_as|become_card|Become'` は `engine/` で 0 件）。`Played` は 10 バイトから 8 バイトに、場の記録 256 の表 `InPlay` は 2,752 から 2,240 バイトに、`State` は 10,422 から 9,910 バイトになった（`cargo test --locked --lib print_sizes -- --nocapture` を main の `f01d634` とこの頭で1回ずつ。`Observation` は 10,554 から 10,042）。
- 購入の答え `BuyAnswer::PayDebt` と `PAY_DEBT_MODE` も消した。返すのは上の一般の手である。
- 準備: `RUNS` の行は Band of Misfits と同じ `plan` 1、`cont` 1、`pins` 1、`in_place`。

### 観測と符号化

Debt は公開である（Dominion-Empires-Rules p.4）。観測は前から `Tokens` を全部持つ（公開の部分。二つの世界の検査で Debt の違いは公開の違いとして比べる）。符号化の版 1 の行は `Tokens` を持たない。[batch-and-python.md](batch-and-python.md) の「版 1 が持たないもの」は、その群に Debt を名指しで入れ、版 2 で足すと決めている。この単位はその決まりに従い、版を 1 のままにした。行は Debt の数を持たないが、返す手の印（モード 7）が出ることで、Debt とコインがどちらも 1 以上であることは分かる。

### 観測の場の記録（直し 1）

- 見つかったこと: `obscheck 3000 5 12000 20261995 1000`（組 33）は組 11457 で `the observations differ where the viewer reads no difference, at Action/0 after Throne Room/0 Stop, in zones` で落ちた。再現し、一時的な出力で読んだ。違ったのは空いた場の記録 1 の世代（`gen`）だけで、片方の世界が 45、もう片方が 46 だった。`Zones::release` が世代を1つ進め、次の使用がそれを使い、`State::observe` は記録の表をそのまま写していた。Debt があって コインがないと、残りの決定が1つずつしかなく、ターンが1手の中で終わり、Clean-up がほかの跡を全部消すので、この違いが残った。
- 残っていたものは何か: 場の記録が増えるのは札を使う時だけ（`Zones::enter_play` を呼ぶのは `turn.rs` の使用と Ratcatcher・Royal Carriage の呼び出し）で、減るのは場を離れる時（`Move::LeavePlay`、場から取る移動、Clean-up。どれも `Seen::BOTH`）と、表が満ちた時に記録を数に変える `settle` だけである。使用も場を離れることも、その時に両方のプレイヤーが見る公開の出来事である。`settle` は 256 の記録が全部使われている時だけ起き（測った最大は 71）、選ぶのは固定されていない記録のうち番号の最も小さいもので、固定はフレームと保留効果から決まる。だから世代と番号に残っていたのは、隠れた札ではなく、観測が忘れるはずの公開の歴史（跡の消えたターンに何回使ったか、どの記録が先に場を離れたか）である。その時に相手が見られなかったことに世代や番号が依る場合は、読んだ範囲で見つからなかった。
- 決まり: 観測が場の記録について持つのは、今場にある記録を公開の事実として読んだものだけである（`Zones::canonical_records`、`State::observe` の写しだけに使い、エンジンの状態は変えない）。
  - 空いた番号は `Played::EMPTY`（世代 0）で、前の記録の世代も残りの欄も持たない。
  - 場にある記録は世代 0 で前に詰め、並びは記録が何であるか（持ち主、札、Moat で守られた人、使用中か）、その記録を指すフレームと保留効果の場所、`by` と `kept` で指す記録と指される記録からの色の細分化の順の鍵で決める（第2回の直しの形。下の「第2回の直し」）。使う時の番号は空いている最も小さい番号なので、前に場を離れた記録で変わるが、この並びは変わらない。細分化で分けられない記録の間だけ、元の番号の順で決める。
  - 参照: `by` と `kept` は動かした番号を指し、フレームの中の `PlayRef`（`Hidden::record` が全部のフレームと手順の欄を渡す。`holds!` の公開の欄の `Me` も）と保留効果の `hosts` は `Relabel` で動かす。場にない記録を指す `PlayRef` は、1つの古い値 `STALE` になる。エンジンの中では何も変わらない（`State` は `Copy` のまま、古い `PlayRef` は世代で古いと分かる）。
  - 符号化の版 1 は場の記録を持たない（`encode.rs` は `Zone::InPlay` を種類ごとの数で読むだけである。`grep -nE '\.gen\b|PlayRef|play\.cards|Played' engine/src/encode.rs engine/src/batch.rs python/rust/lib.rs` は 0 件）。版も並びも変えていない。
- テストと仕込み: `a_record_played_and_released_in_one_world_only_leaves_no_trace`（`obscheck.rs`、Debt なしで組んだ組。前から漏れていたことも示す）、`the_records_in_play_are_observed_as_they_are_now_and_not_as_they_came`（`observe.rs`、空いた記録に別の世代と古い欄を書いた状態と、同じ2枚を逆の順に使った状態が、両方の見る側で同じ観測になる）。`check_mutations.sh` の `observe_copies_the_records_as_they_are`（写しをそのまま使う）と `observe_keeps_the_records_in_index_order`（並びを番号の順にする）。
- 二つの世界の検査の `forgotten`（統括の判断で、この1つの決まりだけ変えた）: 直した後、同じシードの `hand_worlds` の組 5373 が `the viewer can tell, the observations agree, at Action/0 after Treasure/0 Card(CardId(94))` で落ちた。P0 は Debt があってコインがなく、片方の世界で Potion を使い、もう片方で何も使わない。購入は Stop だけで、Clean-up が全部を捨て、引く時のシャッフルが捨て札を山札に入れる。読みの違いはフェイズの答え（`Card(Potion)` と `Stop`）だけで、前は世代の違いだけが観測を分けていた。`forgotten` は今、札を使うフェイズ（Action、財宝、Night）の答えを、同じ手の中で同じプレイヤーの捨て札のシャッフルが後に続く時だけ落とす。答えが見せたのは表向きに使った札（または何も使わないこと）で、その札は今、公開の場所（場、廃棄置き場、Supply、脇）にあれば `visible` が読み分け、シャッフルの後の捨て札にあれば印が残し、シャッフルの前に捨て札に行っていれば見せた札と同じく山札の中にある。ほかの答えとシャッフルのない時は今までどおり残す。テスト `a_shuffle_forgets_a_play_answer_of_the_same_player_only`、`a_potion_played_in_debt_and_shuffled_away_is_forgotten`、`a_forgotten_play_answer_does_not_excuse_a_public_card_the_observation_hides`。仕込み `every_play_answer_forgotten`（全部の使用の答えを落とす）と `observe_hides_the_discard_top`（観測が相手の捨て札の一番上を隠す）。
- 確かめたこと（1回ずつ、`CHECK_THREADS=6`、各回の前に負荷のゲートが CLEAR）:
  - `obscheck 3000 5 12000 20261995 1000`（組 33）: 直す前の頭 b3a6b60 は終了コード 1（組 11457）、直した後は終了コード 0。`forgotten` は前と後で `two_worlds` 1175 と 1175、`sampled_worlds` 1305 と 1305、`hand_worlds` 1147 と 1148、`possessed_worlds` 176 と 176、`throne_worlds` 1105 と 1170（前は組 11457 で止まったので、その後の組を数えていない）。
  - CI の大きさ: 組 32 で main（84dde36）と比べ、`seconds` の行を除いて `selfcheck 2000 200 1 1000`（22 行）と `obscheck 500 5 1000 1 1000` は同じだった。組 33 の `obscheck 500 5 1000 1 1000` も b3a6b60 と同じで、`forgotten` は5つとも変わらない（88、98、94、7、91）。`batch check 5 2000 200 200 20 1` は、`two_worlds` の `states_differ` が 2064 から 2114、`possessed_worlds` の `states_differ` が 799 から 1000 になり、ほかは同じだった。この数は本当の状態と、観測から配った状態が違う組の数で、配った状態は今、正規の形の記録（世代 0、詰めた番号）を持つので、違う組が増えた。行が等しい数（`rows_equal` 2200 と 1000）は変わらない。
  - 速さ: `speed state 32 5000 40 1` と `speed play 32 6000 1 1` を main と頭で交互に2回ずつ。観測1回の中央値は main が 352.3 と 350.0 ns、頭が 563.3 と 565.6 ns で、約 6 割遅くなった。対局（`decisions_per_second`）は main が 925,420 と 905,810、頭が 909,145 と 912,491 で、`play` は観測を呼ばないので変わらない。安くする形は、つながり（`by`、`kept`、フレームや保留効果からの参照）のない記録だけの時に細分化を飛ばして種類の順に並べることと、256 の作業の表を場にある記録の数に縮めることである。この単位では入れていない。

#### 第2回の直し

- main（18425af、見えるログの単位）を合わせた（merge commit）。衝突は `engine/check_mutations.sh` の行の足し合わせだけで、両方を残した。`obscheck.rs` のテスト `potion_pair` は、main が `world_step` の結果に足した記録（`Journal`）を受け取る形に直した。`Zones::apply` と `enter_play` は main と同じで、このブランチは手を入れていない。`view.rs` の `Move` の表と `MOVES` に足す行はない（このブランチは `Move` も動詞も足さない）。
- 正規の形を安くした（`Zones::canonical_records`）。作業の表は場にある記録の数（16、64、256 のどれか）にし、場所はフレームを隠す1回の歩き（`Mask::frames`）で、記録の順位（`HostSet::rank`）で数える。並びの鍵は、記録が何であるか、場所、細分化した色の順で、`by` と `kept` のない時（速い道）は細分化しない。細分化は `by` と `kept` だけを読むので、ない時は前の二つが分けない記録を分けない。どちらの道も同じ並びになることはテスト `the_fast_and_the_slow_path_of_the_canonical_records_agree`（乱数の対局の全部の決定で、両方の見る側の観測が等しい）で、つながりだけで分かれる記録はテスト `records_told_apart_only_by_a_link_observe_alike_wherever_they_sit` で確かめ、速い道をつながりのある時にも取る仕込み `canonical_records_fast_with_a_link` はこのテストで落ちる。
- 速さ: `speed state 32 5000 40 1` を main と頭で交互に。静かな時（負荷のゲート CLEAR、ほかは 0 コア）に main 349.6 ns、頭 376.0 と 381.2 ns。ほかの仕事が 3 コアほど使っていた時の 3 回ずつは、main 364.0、367.5、390.4 ns、頭 400.4、409.4、421.5 ns。約 7% から 10% 遅く、目標の 5% には届いていない。残りの大きなものは空いた記録 256 個を `Played::EMPTY` で埋める 2 KB の書き込み（外すと約 20 ns 速い）。`speed play 32 6000 1 1` は main 778,156、頭 784,952 決定毎秒で変わらない。

### Overlord と Debt の単位で確かめたこと

数はどれも1回の実行の出力である。共有の機械で、ほかの作業と同時に動かしたので、時間は参考にしない。比べた main は `f01d634` である。

- Overlord のない王国の対局が変わらないこと: 同じ build の元から作った2つの release の例（main と、この頭）で、この頭は組 32、main は既定（32）を渡し、`seconds` の行を除いて `diff` した。`selfcheck 2000 200 1 1000`（19 行）、`obscheck 500 5 1000 1 1000`（38 行）、`batch check 5 2000 200 200 20 1`（13 行）、`batch layout`（26 行）は全部同じだった（`CHECK_THREADS=6`）。符号化の版は 1 のままで、`batch layout` が同じなので Python の配列の並びも変わらない。照合の全部の実行（`verify_turns -- --include-ignored`）も、`NATURAL_POOL=32` のこの頭と main で、`keys=`、`longest_queue`、`checked=`、`natural` を含む 75 行が `seconds=` を除いて同じだった（どちらも `31 passed`）。
- 組 33（既定）の自己検査 `selfcheck 2000 200 1 1000`: 両方の手で `panics=0 census_failures=0 invariant_failures=0`、`replay games=200 replays_equal=200 copies_independent=200`。行 `overlord`: Uniform は `played_games=628 bought=6260 tokens_taken=50080 paid_at_phase=48817 paid_at_card=529 turns_ended_with_debt=52223 buys_refused=31714 supply_throne_rooms=868 throne_room_plays=163 carriage_replays=41 possessed_choices=0 possessed_payments=0 possessed_tokens=0`、Greedy は `played_games=544 bought=2857 tokens_taken=22856 paid_at_phase=19926 paid_at_card=695 turns_ended_with_debt=19710 buys_refused=14760 supply_throne_rooms=253 throne_room_plays=91 carriage_replays=75 possessed_choices=67 possessed_payments=147 possessed_tokens=120`。Uniform で 0 の3つの場合は、組んだテスト `in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt` が確かめる。
- 組 33 の `obscheck 500 5 1000 1 1000` と `batch check 5 2000 200 200 20 1` は終了コード 0。5つの二つの世界の検査は `counters_differ=0` で、`compared` と `equal` が等しい。`lossless ... differences=0`、`actor_rows ... mismatches=0`。
- 照合（組 33）: `natural full both agents: games=40000 capped=43 ... wrong=0`。組 32 と比べて `capped`（0 から 43）、`jumps`（0 から 550）、`start_hands_unseen`（17 から 45012）が増えた。Debt があると購入の決定が Stop だけになり、Debt を返せないターンは決定を1つも返さずに過ぎることがあるためで（`jumps`）、照合はそうした境界の手札を数えられない（`start_hands_unseen`）。照合の決まりは変えていない。探索（`verify_turns` の全部の探索）の王国に Overlord はなく、そこでは Debt はいつも 0 である。検証のスキルの同期のコミットは動かしていない。
- `cargo kani`: `Complete - 2 successfully verified harnesses, 0 failures, 2 total.`
- 状態の大きさは上の「Overlord と、消した「なる」形」に書いた。

## M1 が動かす仕組みの通し

grounding の表の行ごとに、どの型で表すかを書く。Throne Room と Caravan、Outpost、Possession の3項目は試金石の第1群の単位で動かした（下の「試金石の第1群」の節）。Moat から Gardens までの基本セットの項目は基本セットの単位で動かした。残りは設計の意図で、動かしていない。

- Throne Room と Caravan: `ActionPhase` が Throne Room を選ばせる。`Choose`（`Option<Slot>`）で Caravan を選ぶと `Step::Play { times: 2, by: Throne Room }`。Caravan が場に入り、Throne Room が Caravan の `keeps` に入る。1回目の使用で `at_next_turn` が保留効果を登録し、2回目は同じ値なので同じ項目の数が 2 になる。Clean-up で、保留効果のホストの Caravan と、その `keeps` の Throne Room が残る。
- Outpost: 使うと、印を立て、`cleanup_draw(3)` と `extra_turn(Outpost)` をいつも書く（2023 年のエラッタ）。`turn_has(Flag::OutpostPlayed)` と `previous_turn_was_mine` を読み、そのターンの最初の Outpost で前のターンが自分のものでなければ `hold_until_next_turn(me)` も書く。これは場に残すだけの項目で、窓には出ず、次のターンの始めに消える（Seaside2nd の PDF 3 ページ目、5 ページ目）。追加ターンを行うかは、列が取る時に決める。
- Possession: `extra_turn(Possessed)`。そのターンに得た追加ターンは、ターンが終わった時に列の最後に入る。Outpost のターンが先、Possession のターンが後である（Dominion-Alchemy-Rules の PDF 5 ページ目）。Possession のターンは1ターンに1つで、同じ人の追加ターンの直後なら取らずに列から外す（2023 年のエラッタ）。そのターン、`State::actor` が所有者を返し、獲得は手順の中で所有者の捨て札に行き、廃棄は `PossessedTrash` に置かれ、Clean-up の後に戻る。Potion は `Cost::potion` と `Turn::potions`。
- Ratcatcher と Royal Carriage: 使うと `to_tavern` で酒場マットへ。`TRIGGERS` が `Live::Tavern` で働く。窓で選ぶと、`fire` が札を場に出し、呼んだ札の `Me` を `Fired::me` に入れてトリガーを動かす（Ratcatcher の単位で動かした）。Ratcatcher はターンの始めの窓で手札を1枚廃棄し、Royal Carriage は `When::ActionResolved` の窓（使ったカードが場に残っている時だけ）で、`Fired::play` を的に `Plan::replay(target, me)` を書く。酒場の札は窓で使用済みにしないので、2枚目も同じ窓で呼べる。
- Inheritance（Inheritance の単位で動かした）: 購入の答え `BuyAnswer::Event`（行動空間の番号は Inheritance のカード番号、増えない）。Buy が残り、7 コインがあり、Debt がない時だけ出る。`Behavior::ONCE_PER_GAME` なので、`Tokens::events_used` の印が立った後は出ない。`EngineFrame::Event` が払い、印を立て、ログに購入を書き、`BUY` フックを動かす。獲得ではない。フックは `Step::Inherit { card: None }` で購入を `Tokens::inherited`（`Heir::Bought`）に記し、Supply の Action で Command でも Duration でもなく、コストが 4 コイン以下で Potion も Debt もない札を必ず選ばせる。選べる札がなければ尋ねずに終わる。選んだ札は `Step::Inherit { card: Some }` が長く脇に置く記録（持ち主あり）にする。その後、そのプレイヤーのターンの間（操られたターンも、そのプレイヤーのターン）、`types_of` は全部の Estate に Action と Command を足す。Estate を使うと、Estate が場に出て（`Play::Entered`）、その `PLAY` が `Step::PlayAside { me, card }` で、使ったプレイヤーの脇の札を `This::Aside` で1回使う（`Play::Aside`）。脇の札は動かず、自分を動かす指示は何もしない。Way がある対局では、Estate の使用に Way を尋ね、脇の札の使用には尋ねない（`docs/rules/cards/adventures.md` の Inheritance）。
- Druid: 準備で Boon の山から3つを `FateDecks::druid` に表向きに置く。答えの型は `Boon`（`BOONS` の番号）で、`Choice::Card` にその Boon のカード番号を出す。`receive_druid_boon` が受け取り、Boon は Druid の脇に残る。
- Werewolf: `phase()` が Night なら `hex_others(me)`。Hex を1枚だけめくり、この使用で守られていない各相手がそれに従う（Dominion-Nocturne-Rules の PDF 3 ページ目）。Night でなければ3枚引く。どちらでも Attack なので Moat の窓が開く。
- Hex から来る State と Turn の印: `take_state` が `Tokens::states` に印を立て、同じカードの裏の面を外す。Buy フェイズの始め（`When::BuyPhaseStart`、Action フェイズの終わりで最初の財宝の前）に、State のカード `Envious / Deluded` のトリガー（`Live::Held`）が `return_state` で返し、`Flag::NoActionBuys` か `Flag::EnviousTreasure` を立てる。購入の候補と、Silver と Gold が読む `turn_has` に効く（Dominion-Nocturne-Rules の PDF 10 ページ目）。Miserable と Twice Miserable は `SCORE` で終わりに引かれる。
- Pooka と Cursed Gold: Pooka の `COMPANIONS` が Heirloom の Cursed Gold を名指しし、準備が初期の Copper を1枚置き換える。Cursed Gold は `Autoplay::Unsafe` で、まとめて出すモードでは出ない。
- Way of the Mouse（Way of the Mouse の単位で動かした）: `Kingdom::from_names(piles, ["Way of the Mouse"])` の後に `with_mouse(名前)` で脇の札を名指す。準備は、王国にある札、2 か 3 コインでない札、Duration、Command、Action でない札、エンジンが動かさない札、Way のない名指しを `SetupError::Mouse` で拒み、名指しのない Way は `start` で拒む。脇の札は種類の最後の `Slot` になり、山を持たず、持ち主のない長く脇に置く記録（`Zones::set_aside_for_game`）として両者に見え、`Landscapes::mouse` がその種類を持つ。Action の札の使用ごとに、`Played` の窓の後で `ChooseWay` を尋ねる（答えは Stop が札の指示、`Choice::Card(Way の札番号)` が Way。行動空間の番号は増えない。2つの答えがいつもあるので、規則が自分で答えることはない）。Way を選ぶと、`WAY` フックが `Step::PlayAside` を書き、脇の札を `This::Aside` で1回使う。その使用には Way を尋ねない（Q-0019）。札の指示は動かないので、Way だけで使った Duration は保留効果を登録せず、Clean-up で捨てる（Dominion-Menagerie-Rules の PDF 3 ページ目、14 ページ目）。ログは `view::Play::Aside`、観測の確かめの動詞は「play aside」。
- Trait（Cheap、Reckless）: 各カードの `TraitRule`。Cheap は `cost_of` で 1 下げ、Reckless は `Playing { follow: 2 }` と、場から捨てる時の山への返却。
- Band of Misfits と Overlord: F1 のとおり。どちらも `Plan::play_supply` で Supply の札を置いたまま使い、Throne Room や Royal Carriage で使い直すたびに選び直す（Q-0007）。Debt は `Cost::debt` と `Tokens::debt`、返済は手番のプレイヤーのどの決定でも出る `Choice::PAY_DEBT`（Q-0021 の答え B。下の「Overlord と Debt の単位」）。
- Tomb: ランドスケープの `TRIGGERS`（`When::Trash`、`Live::Table`）。`add_vp` は Possession のターンでも、受け取る人に行く（所有者に行くトークンは Debt だけ。2023 年のエラッタ）。
- Merchant: `this_turn(owner, When::Played, FirstSilver)`。`wants` が、`Fired::play` が持ち主（`Fired::player`）の Silver で、このターン初めての Silver（`played_this_turn == 1`）の時だけ働く。2枚の Merchant は同じ値なので、数 2 の1項目になる。
- Moat、Militia、Bureaucrat、Bandit、Witch: Attack を使うと、効果の前に各相手の `Window(AttackPlayed)` を開く。Moat は `Fired::attack` を `unaffected` に渡して印を付け、`EachOther` が飛ばす。Militia は集合を選ばせ、Bureaucrat は `reveal_topdeck` で見せながら山札の上へ（手札に勝利点が無ければ手札全部を公開）、Bandit は上の2枚を表向きの脇の群に出して選ばせ、残りを捨てる。Witch は Curse の獲得。
- Sentry、Library、Harbinger、Vassal、Artisan: Sentry は上の2枚を見て、位置ごとに廃棄、捨てる、戻すを選び、2枚とも戻して種類が違えば順を選ぶ（`place_known`）。見た札のない位置は尋ねない。Library は `draw(..).after(..)` で1枚ずつ引き、Action なら脇に置くかを尋ねる。Harbinger は捨て札から山札の上へ。Vassal は山札の上を表向きに捨て、`after` で受け取り、Action なら使うかを尋ねる。Artisan は手札への獲得と、手札から山札の上への移動。
- Cellar、Chapel、Poacher、Council Room、Gardens: Cellar は集合を捨ててその枚数を引く。Chapel は 4 枚までの集合を廃棄する。Poacher の集合の大きさは、選ぶ時点の空の Supply の山の数（`empty_supply_piles`）と手札の少ない方。Council Room は相手にも1枚引かせる。Gardens は `owned`（手札、山札、捨て札、場、マット、脇の札）を 10 で割る。

## 審査の9つの負荷ケース

型の上で追ったものである。1 は試金石の第1群の単位で動かした（テスト `of_two_throne_rooms_only_the_one_that_played_the_caravan_stays`。PR 21 のレビューの後で規則を直した）。2 のうち Militia、操る人の Moat、獲得は同じ単位で動かした（`engine/src/cards/alchemy/possession.rs` のテスト）。Band of Misfits と残りは動かしていない。

1. Throne Room が Throne Room を使い、それが Caravan と Village を使う: TR2 は Caravan と Village の `keeps` に、TR1 は TR2 の `keeps` に入る。Caravan は保留効果のホストなので残り、Caravan を直接使った TR2 も残る。TR1 は Caravan を直接使っていないので、そのターンの Clean-up で捨てる。Village も残らない。保留効果は同じ値なので1項目で数が 2、ホストはどちらも Caravan。
2. Possession のターンに Militia、所有者の Moat、Band of Misfits、獲得: 決定は所有者が答える。Militia の窓は所有者のもので、所有者が自分の Moat を出す（Dominion-Alchemy-Rules の PDF 5 ページ目）。Band of Misfits は Supply の札を `types_of` で見る。獲得は所有者の捨て札へ行き先ごと変わる（F7）。勝利点トークンは操られた人に残り、Debt だけが所有者に行く（2023 年のエラッタ）。
3. Sentry で1枚廃棄、1枚戻した後、5枚引く途中でシャッフル: 戻した札は本人だけが知る山札の位置。引く手順は1枚ずつ取り、山札が空になった所でシャッフルの窓を通る。捨て札の見た印は消える。相手は廃棄された札だけを知る。山札の札を捨て札へ送ってからシャッフルする操作は、1枚ずつにすると結果が変わるので、そうした動詞は一括の手順にする。
4. Library で Action を脇に置きながら山札が尽きる: 脇の札は表向きの群（数）にあり、シャッフルに入らない（Dominion2nd の PDF 13 ページ目）。引いた札は `after` の続きが受け取る。最後に `discard_aside` が群を捨てる。
5. ターンの始めに Caravan、酒場の Ratcatcher、Reckless か Cheap の山: 窓の候補は Caravan（保留効果）と Ratcatcher（酒場の札）の2つで、本人が順を選ぶ。必須の Caravan が残る間は Stop を出さない。Caravan と Ratcatcher の分は Ratcatcher の単位で動かした（テスト `with_caravan_s_draw_waiting_the_player_orders_the_call_and_the_draw`）。Reckless と Cheap はターンの始めの効果ではない。後の拡張のランドスケープや State の始めの効果も `Source` で同じ窓に並ぶ。
6. Night の Werewolf と、山札を公開させる Hex、State を与える Hex: Hex は1枚だけめくり、各相手が従う（`hex_others`）。12 枚の Hex はこの回でカードのファイルにした。War は `reveal_top(..).after(..)` を繰り返し、Famine は `reveal_top`、`discard_aside_of(Action)`、`shuffle_aside_into_deck`、Bad Omens は `deck_to_discard` の後に `discard_to_deck_shown` と `reveal_discard`、Haunting は `topdeck`、Delusion と Envy と Misery は `take_state`。Deluded と Envious は Buy フェイズの始めの窓で返され、印になる。
7. Inheritance の Estate を Throne Room で使う、Band of Misfits の対象に Estate: 買った人のターンには、Throne Room の `allows` が `types_of` で Estate を Action と見て、Estate を2回使い、毎回脇の札を使う。Band of Misfits と Overlord は、Estate の山が Command なので選べない（G6）。Inheritance の単位で動かした（テスト `throne_room_plays_an_estate_twice`、`band_of_misfits_and_overlord_cannot_play_an_estate`）。
8. 後のマイルストーン: 下の「後のマイルストーンの仕組み」。
9. AI の側: サンプリングは観測を1回コピーし、相手の見えない位置に `unknown` の数から配る。状態に未来がないので、ノードごとに新しい `Chance` で進められる。観測とサンプリングはどの決定点でも定義する。相手の決定点では、フレームの宣言どおりに札を隠し、止まった決定に手がある配り方だけを引く（統合の単位）。観測の単位でも統合の単位でも、どの決定点でも両方の見る側について往復を確かめた。費用は暫定で測った（「観測、サンプリング、ログ（観測の単位）」）。

## 場の記録の容量（m1-record-capacity、m1-record-capacity-2）

場の札のうち区別の要るもの（Throne Room と、それが使った札。後の効果を持つ Duration）は `IN_PLAY_CAP` の記録の表に入り、ほかは数に落ちる。入れ子の使用は1段ごとにフレームの積み（`STACK_CAP`）を1つ使う。準備は王国ごとの上限 `pinned_bound` と `stack_bound` が容量を超える王国を拒む。この節は、記録が区別を要る間、全部の拡張で要る数、その数に合わせた表の形、測った費用、カードの単位が守ることを書く。

### 規則

記録が区別を要るのは、次のどれかの間だけである（`Zones::pinned`）。

1. 使用中（`InPlay::busy`）。使用か、使用の後の窓が開いている。Throne Room の2回目の使用も、Royal Carriage の呼び出しによる使用も、使われる札の使用中の間に起きる（`EngineFrame::NextPlay` が `plays_left` を数え終えるまで使用中は外れない。Royal Carriage はその札の `ActionResolved` の窓で呼ばれる）。
2. 保留効果のホスト。
3. ホストか使用中の札を、使ったか使い直した札（`staying` をホストと使用中の記録に掛けたもの）。ホストを使った札はクリーンアップで一緒に残る。使用中の札を使った札は、その使用が後の効果を登録すれば残る札になるので、使用が終わるまで固定する。

「使った」「使い直した」は `Zones::keep` が記録する（G2）。表は記録ごとに2つの番号を持つ: `by` はその記録を場に入れた使用の記録（Throne Room、Band of Misfits）、`kept` はその記録が使い直した記録（Royal Carriage）。記録は1回の使用で場に入るので `by` は1つで足り、Royal Carriage の記録は場にある間に1回だけ呼ばれるので `kept` も1つで足りる。2回使われた Throne Room は2枚の札の `by` に入り、何枚の Royal Carriage が同じ札を使い直しても、それぞれの `kept` に入る。両方が埋まった記録をさらに `keep` すると、`keep` は止まる（その時は記録の形を広げる）。今の札の対局がそこに届かない理由は、`Zones::keep` の注釈に書いた。`keep` を呼ぶのは `Step::Play` だけで、`enter_play` が返したばかりの、保管者のいない記録に対してである。だから `by` が埋まり、`kept` の枝には使い直す札（次の Royal Carriage の単位）だけが入る。入れ子の最も深い鎖でも `kept` が埋まらないことを `the_deepest_chain_reaches_the_stack_bound` が各手で見て、使い直しの形（Throne Room が使った Caravan を2つの記録が使い直す）は `a_record_kept_by_a_throne_room_is_replayed_by_each_record_that_keeps_it` が、2つの保管者のある記録を使い直す記録が止まることは `a_record_that_replays_two_records_with_keepers_stops_the_game` が確かめる。

### 健全である理由

数に落ちた札が区別をまた要るのは、だれかがその記録の取っ手（`PlayRef`）を後で読む時だけである。取っ手を作れるのは `zones.rs` だけで、カードのコードは作れない（B6）。取っ手を持つのは、進行中の使用の `Me`（その札は使用中で固定）と、保留効果の `hosts`（固定）である。種類ごとに、全部の拡張で場の札を見る札を `data/cards` の名前で挙げる。

- 札を使う札（Throne Room、King's Court、Procession、Crown、Mastermind、Specialist、Counterfeit、Royal Carriage、Citadel の効果、Daimyo、Flagship、Vassal、Golem、Herald、Conclave、Courier、Necromancer、Black Market、Storyteller、Crystal Ball、Sauna）: 使う札を繰り返すのは、使われる札の使用中の間（規則の 1）。使った札が Duration なら、規則の 2 と 3 で残る。
- 場にある札をあとで使い直す札（Scepter）: その札は使用中でも、ホストでもないことがある。Scepter の単位は、数に落ちた札を種類で選び、新しい記録で場に入れ直す（`enter_play` を `Loc::InPlay` から）。
- 別の札を置いたまま使う札（Overlord、Band of Misfits、Inheritance の Estate）: 使用中の間は固定（規則の 1）。どれも置いたまま使うので、記録を増やさない（単位 4 で、Overlord が選んだ札に「なる」形と規則「別の札として振る舞う」を消した。Inheritance の単位で、Estate が脇の札として振る舞う旧い形を消した）。
- 場の札を動かす札と数える札（Bonfire、Treasury、Alchemist、Herbalist、Scheme、Walled Village、Hermit、Peddler、Horn of Plenty、Bank、Grand Market）: 種類か型で選び、数えるので、数で足りる。自分を動かす札（Encampment、Mining Village）は、その時に使用中か、後の効果のホストである。
- 呼ばれる Reserve（Ratcatcher、Royal Carriage、Coin of the Realm、Guide、Duplicate、Transmogrify、Wine Merchant、Teacher）: 呼ばれた記録は使用中ではなく、呼んだトリガーが `Fired::me` で読むのはその場だけである。
- 手札から反応として自分を使う札、得た時に札を使う札（Caravan Guard、Falconer、Sheepdog、Black Cat、Village Green、Guard Dog、Trail、Weaver、Gondola、Mining Road、Sailor）: 使用中の間は固定。別の種類の札の使用の中で札を使うので、上限の式では、その使う札の分を自分の `pins` に足す（下）。

表が大きいので、普通の対局では表が満ちず、数に落とすことは起きない。規則を本物の対局で確かめるため、テストだけの切り替え（`Zones::settle_eagerly`）が、場に入るたびに規則が許す記録を全部数に落とす。同じ対局を両方で進め、1局ごとのダイジェスト（各手の決定、選択、合法手の数、その手の後の公開の枚数とスタックと保留効果の数を 64 ビットに畳んだもの。場の記録の表は入れない）を局ごとに比べる。違えば最初に違う局の番号を出して失敗する。テスト `settling_every_record_the_rule_allows_changes_no_trajectory` が Uniform と Greedy の各 1,000 局で確かめる（落とした側は場の記録の最大が小さく、落としたことが分かる）。ホストだけを固定し、それを使った札を固定しない規則にすると、Uniform の 97 局目（0 起点）から道が変わって失敗する（`check_mutations.sh` の `pinned_hosts_only_on_real_games`）。切り替えが規則の許さない記録を1つ（場に入るたびに、固定された記録の先頭）落とすようにすると、Uniform の 3 局目で失敗する（手で植えて確かめた）。

### 上限の式

`pinned_bound = 1 + Σ（種類の pins × 山の枚数）`。固定された記録はどれも場の1枚なので、1枚が数えられるのは1回だけである。`pins` が 1 の種類は、Duration（後の効果のホスト）、札を使う札（使用中か、ホストを使って残る）、別の札として振る舞う札。`pins` が 0 の札は札を使わず、今の札では、その使用中に別の札を使うものがない（Moat は公開するだけ、Ratcatcher はターンの始めに呼ばれる）。使用中の記録の鎖に入る `pins` 0 の札は一番内側の1枚だけで、それが最初の 1 である。`stack_bound` は、最も深い種類の深さに、札を使う札1枚ごとに1段を足す（`card_players`。置いたまま使う札は2段）。

### 全部の拡張の天井（保守的な規則）

`tools/cards/capacity.py` が `data/cards` から数える。カードの効果を読まない規則で、出す値は天井であって、選んだ容量ではない。1行目にそう書き、警報のテストの名前を挙げる。

- 型に Action、Duration、Night、Reaction、Treasure のどれかを持つ札は、1枚ごとに記録を1つ固定し、別の札を使う（鎖の1段）としてよい。Treasure は作業の指示の規則にはなかったが、Treasure にも札を使う札があるので入れた（入れない時の全体の値も下に書く）。Command の型の札は、Supply の札を置いたまま使えるので2段と数える。
- 王国は、その拡張（全体では全部の拡張）の山のうち重い 12 山: 10 山と、災いの山と、札や Landscape が足すもう1つの山。
- 山の枚数は `[pile].count`。なければ1種の山は 10（勝利点の札は2人で 8、3人と4人で 12）、何種かの山は1種1枚。
- 王国の外の札: `[pile].group` が王国の札と同じ札（Traveller、報酬、Madman、Mercenary、Bat、Heirloom、Zombie）はその山に足す。どの王国の札とも結ばれない組（Spoils、Horse、Ghost、Imp、Will-o'-Wisp、Wish、Loot、Shelters）は、その拡張の王国に全部を足す。Ruins は Looter の型の札がある拡張で、全部（50 枚）を1回足す。
- データにない枚数は、各拡張の説明書の内容物の一覧から取った（Dark Ages、Adventures、Nocturne、Plunder。スクリプトの `COUNTS` に出所を書いた）。Cornucopia & Guilds の説明書はないので、報酬は1種 10 枚と置いた（多めの仮定）。Black Market の山の札は1枚ずつで、山の枚数は決まりがないので数えていない。Black Market を動かす単位が山の枚数を決め、その枚数を足す。

| 拡張 | 記録 2人 | 記録 4人 | 鎖の段 2人 | 鎖の段 4人 |
|---|---:|---:|---:|---:|
| adventures | 163 | 165 | 162 | 164 |
| alchemy | 111 | 111 | 110 | 110 |
| allies | 153 | 153 | 152 | 152 |
| cornucopia | 181 | 181 | 180 | 180 |
| dark-ages | 228 | 228 | 237 | 237 |
| dominion | 121 | 121 | 120 | 120 |
| empires | 121 | 121 | 130 | 130 |
| guilds | 121 | 121 | 120 | 120 |
| hinterlands | 121 | 123 | 120 | 122 |
| intrigue | 121 | 127 | 120 | 126 |
| menagerie | 151 | 151 | 150 | 150 |
| nocturne | 213 | 213 | 212 | 212 |
| plunder | 151 | 151 | 160 | 160 |
| promo | 101 | 101 | 120 | 120 |
| prosperity | 121 | 121 | 120 | 120 |
| renaissance | 121 | 121 | 130 | 130 |
| rising-sun | 121 | 121 | 130 | 130 |
| seaside | 121 | 123 | 120 | 122 |
| 全体 | 471 | 471 | 470 | 470 |

- 全体の最悪の王国は Joust、Peasant、Page、Vampire、Urchin、Rats、Hermit、Wizards、Tracker、Townsfolk、Shepherd、Secret Cave の 12 山と、結ばれない組の全部。Treasure を除くと 425 と 424。天井は、記録 471、フレーム 475（鎖の 470 段に最も深い種類の深さを足す）で、テスト `the_ceiling_of_the_conservative_rule_is_what_capacity_py_reports` が上限の関数を通した値を `capacity.py` の値と突き合わせる。容量とは比べない。
- 3人以上の対局はエンジンにない（`Player::COUNT` は 2）。4人の列は、その時に容量が足りるかを見るためである。

### 決めた容量: 256 と 256

統括の決定（2026-12-18）。`IN_PLAY_CAP = 256`、`STACK_CAP = 256`。測った3つの大きさ（下の表）の真ん中である。

512 は、12 山の全部の札が一度に記録を持つ天井（471）から来た。実際の王国はそこに届かない。エンジン自身の固定の規則では、記録を固定するのは Duration、札を使う札、別の札として振る舞う札だけで、全部の拡張の最悪の 10 山の前の単位の見積りは、121 と、Supply の外の札だった。その天井のために、全部の対局の全部の決定で、複製が 5.8 倍、観測が 2.7 倍遅くなるのは、探索と自己対戦が目的のエンジンには割に合わない。そこで 471 は天井として書き、容量にはしない。

256 が足りなくなる時を知らせるのは、実際の行を読む Rust のテスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity`（`engine/src/setup.rs`）である。カードの単位が、ある合法の王国を上限の外に出す行を足した日に、CI で落ちる。その時の直し方は、定数2つを上げること（測った費用は 512 の行）、または Duration を数で持つことである。

テストは標本ではなく最悪の場合を取る。理由は上限の式の形にある。
- 記録: `pinned_bound` は 1 に、王国の種類ごとの `pins` と山の枚数の積の和を足した値である。別々の山の和なので、`Kingdom` の山の数（`PILES` の 11、10 山と災い）で最大になるのは、行のある王国の札のうち積の大きい 11 山である。テストはその 11 山で王国を作って `pinned_bound` と 1 に積の和を足した値が等しいこと、各山1つの王国の `pinned_bound` がその山の積に 1 を足した値であること（式が山ごとの和であること）を確かめる。基本の札と Potion の行、Supply の外で行のある札は、`RUNS` の `pins` と枚数で足す（今はどれも 0）。
- フレーム: `stack_bound` は、種類ごとの深さの最大に、札を使う札の山ごとの「段 × 枚数」の和を足した値である。深さは `fires` と `starts` が大きいほど深いので、表全体の最大の `fires` と `starts` で最も深い種類の深さを取り、それに札を使う札の大きい 11 山の和（置いたまま使う札は2段）を足した値は、どの王国の値も超えない。テストは、札を使う札の全部と、`fires` が最大の札と `starts` が最大の札を入れた王国を作り、準備の `stack_bound` がその値を超えないことを確かめ、両方を出力する。

今の行で出す値（`cargo test -- no_legal_kingdom --nocapture`）:
- 記録: 最悪の王国は Throne Room、Vassal、Caravan、Outpost、Band of Misfits、Royal Carriage、Overlord と、`pins` が 0 の 4 山で、71、余りは 256 − 71 = 185。Supply の外の行はない（0）。
- フレーム: 札を使う札は Band of Misfits と Overlord（2段 × 10 ずつ）、Throne Room、Vassal、Royal Carriage（10 ずつ）で 70 段。最も深い種類は Witch の行（`fires` と `starts` に表の最大の 2 と 2 を当てて数える）で、上限は 77、余りは 179。Band of Misfits、Overlord、Throne Room、Vassal、Royal Carriage、Moat、Caravan、Witch の王国が準備の値で 77 を要し、上限に届く。

本物の鎖が要る段: 段は札を使う札1枚ごとに1つで、1つの鎖に同じ物理の札は2度入らない（使用中の札は場にある）。したがって鎖の長さは、王国の札を使う札の枚数以下である。11 山がどれも札を使う札で、全部が置いたまま使う札だとしても 11 × 10 × 2 = 220 段で、これに最も深い種類の深さ（今の表で 7）を足しても 256 に収まる。今の札では 70 段と 7 で 77（上）。

### 1局の札の総数（`DECK_CAP` は 1024）

`DECK_CAP` は 1人の山札が持てる札の数で、1局の札の総数の上限でもある（`Zones::new` が超える対局を拒み、準備が `SetupError::Capacity` の「cards in the game」で返す）。320 から 1024 に広げた（`m1/deck-capacity`）。上限は、`tools/cards/capacity.py` の `deck_bound` が `data/cards` から数える。2人の対局（`Player::COUNT`）について次を足す。

- 基本の山と初期の山札 206（Copper 60、Silver 40、Gold 30、Potion 16、Platinum 12 はデータの枚数。Estate、Duchy、Province、Colony は2人の枚数 8 で、初期の山札の Estate 6 を足す。Curse 10）。
- 王国の山: 札の枚数が多い 10 山（山の札と、`[pile].group` で結ばれた Supply の外の札を足した枚数）。山を足す札（Young Witch の bane、Ferryman）は、その 10 山の1つを使い、もう1山を足す。Divine Wind は 10 山を足す。結局、大きい 20 山と山を足す 2 つで 436（Joust と Rewards の 70、Page と Peasant の 30、20 の山が 4、16 の山が 12、14 の山が 1）。
- どの山にも結ばれない Supply の外の組の全部（Spoils 15、Horse 30、Ghost 6、Imp 13、Will-o'-Wisp 12、Wish 12、Loot 30）で 118。札が要る王国の山は数えない（結びはデータにない）。Ruins は最初の1人の後の1人ごとに 10 で、10。Shelters は初期の Estate の代わりなので足さない。
- Way of the Mouse が脇に置く 1 枚。

合計は 771 で、それ以上の対局はない（上限であって、きつい値ではない。結ばれない組の全部と Divine Wind の 10 山は、同じ王国には要らない札まで数える）。数えないのは Black Market の山で、その枚数を決める規則がない（Black Market を動かす単位が数えて足す）。1024 は 771 を 2 の冪に切り上げた値で、余りは 253 枚である。Black Market の山、データが持たない山の枚数（Cornucopia & Guilds の Rewards は、説明書がないので 1 種 10 枚と置いた）、後の拡張に備える。`capacity.py --check`（CI の `10-cards.sh`）は、`DECK_CAP` が `deck_bound` を下回ると失敗する。データが変わって上限が上がれば、定数を上げる。

統括の前の値 726 は、同じデータの枚数を 4人で数えた値である（12 山、Ruins の全部 50、Shelters の全部 18。`capacity.py` の `cards_in_game` が今も出す。2人では 682）。2人の対局について数え直し、Ruins を 10、Shelters を 0 に直し、Divine Wind の 10 山を足したので、771 になった。

幅を確かめた型（最大は 1024 の山札と、1種 255 枚）:

| 型 | 幅 | 最大 | 判定 |
|---|---|---|---|
| `Deck::len` | `u16` | 65,535 | 足りる |
| `Counts` の1種 | `u8` | 255 | 足りる（`Zones::new` が 255 を超える種を拒む） |
| `Counts::total` | `u16` | 16,065 | 足りる |
| `Zones::size`、観測の `size` と `deck_position` の位置 | `u16` | 65,535 | 足りる |
| 動きの山札の位置（`Look`、`DeckTop`、`DiscardFromDeck`、`PlaceKnown`） | `u8` | 255 | 札が決める上からの窓（今の札は 4 まで）。山札全体は指さない |
| `Outcome::moved`（`turn.rs`） | `u8` | 255 | 255 で止まる。エンジンは零か零でないか、または小さい枚数としてしか読まない（`turn.rs` の `o.moved + 1` は止まる足し算）。`State` の `EngineFrame::Deliver` が持つので、広げると `Frame` が 15 から 16 バイトになり `State` が約 300 バイト増える。広げない |
| 記録の `count`（`view.rs` の `Entry::Moved`、`Act::Moved`） | `u16` | 65,535 | 足りる。`Zones::apply` が知る `u16` の枚数（`zones::Done`）を、日記（`Journal`、`State` の外）が受け取る。1回の動きが 255 枚を超える対局は今の札でも作れる（レビューの 286 枚の王国で、1人が 260 枚を持ち、シャッフルが 260 枚を動かす）ので、`u8` にすると記録が 255 と言う。テスト `the_log_counts_a_move_of_more_than_255_cards_whole`、植え `log_count_narrowed_to_u8`。`State` は 11,318 バイトのまま |
| 決定の枚数（Cellar の `max`、Poacher、Militia の `excess`） | `u8` | 255 | 255 で止める（`.min(u8::MAX as u16)`）。手札が 255 枚を超える決定は今の札では起きない: Militia の相手の手札は他人の手番では Council Room（と Overlord が使う Council Room）でしか増えず、最大でも約 65 枚（レビューの上限）。Cellar と Poacher は自分の手番の手札で、255 枚を超えるには 1 手番に引き続ける札が要る。255 を超えた時は、決定が選ばせる枚数が 255 で止まる（Militia なら、相手の手札が 3 枚より多く残る）。手札に上限なく加える札を足す単位で見直す。この単位では決定の枚数を広げない |
| 符号化の版 1 の `deck_position`（`encode::DECK`） | 320 の位置 | 320 | 足りない。符号化は変えない。`encode::check_setup` が、320 枚を超える対局を、バッチ環境（`BatchError::Setup`）と Python の `Game` の準備で拒む。`encode` は、山札が 320 を超えれば今もエラーを返す。版 2 の単位で広げる |
| `obscheck.rs`、`selfcheck.rs` の引く回数の上限 | `u64`（ターン数 + 2 に `DECK_CAP`） | | 足りる。上限が 3 倍になるので、終わらない対局を捕まえるまでが長くなる（通る対局には影響しない） |

測った費用（Apple M4 Max、load gate は各回 CLEAR、1 分の load average は 2.3 から 3.2。main の 87c4670 と b031120 を交互に 7 回、1 スレッド、中央値）: `size_of::<State>()` は release のビルドで 9,908 から 11,316 バイト、`Observation` は 10,040 から 11,448（`speed state` の `sizes` の行）。テストのビルド（`print_sizes`）は、どちらも 2 バイト大きく、`State` は 9,910 から 11,318、`Observation` は 10,042 から 11,450 である（2 バイトの差の理由は調べていない）。増えた分はどちらのビルドでも 1,408 バイト。`speed state 32 5000 40 1` の複製は 104.3 ns から 138.9 ns（+33.2 パーセント）、`observe` は 367.1 ns から 405.6 ns（+10.5 パーセント）、複製を除いた 1 手は 638.1 ns から 645.4 ns（+1.1 パーセント）、`encode` は 1,180.2 ns から 1,186.0 ns（+0.5 パーセント）、`actor_row` は 1,706.0 ns から 1,748.1 ns（+2.5 パーセント）。`speed play 32 4000 1 1` は 1 秒に 931,413 から 915,774 決定（-1.7 パーセント）。ただし、この行は、関係のない変更でコードの分かれ方（codegen unit）が変わるだけで数パーセント動くことを、後で測った（同じ機械で、別の変更が -5.8 パーセント、`codegen-units = 1` では差なし）。-1.7 パーセントは、その揺れの中にある。複製と `observe` の増加は、大きさの分で、揺れではない。CI の大きさの `selfcheck 2000 200 1 1000` の出力は、`seconds` の行を除いて同じである。観測の中央値の増加が 5 パーセントを超えるので、この単位では直さず、報告に書いた。原因は、観測が山札の位置の配列（山札ごとに `DECK_CAP` バイト）をそのまま持つことと、複製が配列の全部を複製することである（プロファイルは取っていない。大きさの差 1,408 バイトからの推定）。直す案は、山札を対局ごとの上限に合わせた長さの配列（準備で決まる定数）に持つことと、位置を 2 ビットずつに詰めることである。前者は `State` の型が対局ごとに変わるので総称にするか、準備で上限別の型を選ぶ必要がある。後者は位置の読み書きが遅くなる。

### 表の形と、測った費用

前の形は記録ごとに `keeps`（記録数のビットの集合）を持ち、表の大きさが記録数の2乗で育った。この単位で変えたこと:

- `keeps` をやめ、記録ごとの2つの番号 `by` と `kept`（`u16`）にした（上の規則）。使われない `seq` を消した。記録は 10 バイト。
- 生きている記録と使用中の記録は、表の外の2つのビット集合（`InPlay::live`、`busy`）にした。空きを探す、場の札を数える、クリーンアップで残す札を選ぶ時は、表を全部なめずに、生きている記録のビットだけをたどる。
- `HostSet`（保留効果のホスト、クリーンアップの引数）は `IN_PLAY_CAP` ビット（256 ビット、32 バイト）。バイトの配列のままなので、`PendingEffect` に整列を足さない。
- `PlayRef` の番号は2バイト（バイトの配列で、フレームに整列を足さない。`Frame` は 15 バイトで `FRAME_MAX` の 16 以内）。`Inline` の長さは `u16`（フレームの積みが 255 を超えるため）。

`docs/design/speed.md` の手順で測った。値は 5 回の中央値、括弧は最小から最大。測った場所は2つある。

1. 統括の決定の元の測定（前の版の作業。各回の前に負荷のゲート。30 回とも、ほかの処理は約 1 から 3 コア、`THREADS=12`。main と 512 は交互に、256 はその後に続けて測った）。
2. 256 に決めた後の、この木での測り直し。`speed state 31 5000 40 <種>` と `speed play 31 6000 1 <種>` を、main（f845ac5）と頭で交互に、種 1 から 5 で動かした。各回の前に負荷のゲートを動かし、20 回とも CLEAR だった。ほかの処理は 4 から 11 コア（`THREADS=4` から 11）、1 分の load average は 12.7 から 16.8 と、1. より機械が混んでいた。

| 形 | `State` バイト | 複製 ns | `step`（複製を除く）ns | `observe` ns | 1 スレッドの対局 局/秒 |
|---|---:|---:|---:|---:|---:|
| 2.（この木）main | 5,734 | 60.4（58.2 から 63.1） | 703.0（655.1 から 735.8） | 250.0（241.5 から 254.4） | 2,058.5（1,653.6 から 2,161.0） |
| 2.（この木）256 記録、256 フレーム（選んだ） | 10,420 | 116.9（112.5 から 124.4） | 664.0（636.0 から 704.4） | 364.6（350.0 から 365.4） | 2,163.4（1,687.1 から 2,195.3） |
| 1. main（64 記録、96 フレーム） | 5,734 | 55.6（55.2 から 56.7） | 655.5（645.7 から 678.0） | 233.3（230.0 から 233.8） | 2,258.8（2,244.1 から 2,308.6） |
| 1. 256 記録、256 フレーム | 10,420 | 116.3（113.1 から 118.7） | 630.9（617.1 から 651.4） | 349.4（348.1 から 350.8） | 2,345.1（2,315.2 から 2,355.7） |
| 1. 512 記録、512 フレーム（天井に合わせた形、選ばなかった） | 17,652 | 322.3（318.4 から 325.8） | 653.4（634.2 から 662.8） | 624.2（619.2 から 626.2） | 2,297.6（2,276.3 から 2,346.4） |

2. の値は 1. と、複製で範囲が重なる（116.9 と 113.1 から 118.7）。`observe` は 1. の範囲より 4% 高いが、同じ回の main も 7% 高く（250.0 と 233.3）、比は 1.50 から 1.46 になった。混んだ機械の揺れと読む。決定の表と食い違う値はない。

- 対局と `step` は変わらない（範囲が重なる）。乱数の対局は状態を複製せず、`step` が触るのは使っているフレームと生きている記録だけだからと読む。1 スレッドの対局の限りは合法の選択の数え上げである（`docs/design/speed.md` の標本）。
- 256 の複製は main の 2.1 倍（1. の値。この木では 1.9 倍）で、大きさは 1.8 倍である。複製のたびに `step` を1回進める探索では、1手が 711 ns から 747 ns になる（約 1.05 倍）。`Observation` は覆った `State` を持つので、`observe` は 1.5 倍になった。バッチの行（`actor_row`）は観測の構造体を作らず、変わらない。
- 直し方の費用（512 に上げる時）: 複製は main の 5.8 倍（256 の 2.8 倍）で、大きさの 3.1 倍より速く育つ。バイトあたりでも遅い（5,734 バイトで 1 ns に 103 バイト、17,652 バイトで 55 バイト）。理由は調べていない。探索の1手は 976 ns（約 1.37 倍）、`observe` は 2.7 倍になる。これが、天井に合わせた 512 を選ばなかった理由である。
- 大きさの内訳（`print_sizes`、256 記録、256 フレーム。この頭のテストの構成で測った）: `State` 10,422（`eager` の欄が 2 バイト足す。release の `State` は 10,420、`speed` の例が出す）、フレームの積み 3,842（256 × 15 + 2）、場の記録 2,752、保留効果 1,250。512 記録、512 フレームの形（選ばなかった）では、フレームの積み 7,682、場の記録 5,374、保留効果 2,018（前の版の測定）。
- `print_sizes` の予算を 8 KiB から 11 KiB（測った 10,420 バイトの次の KiB）にし、測った複製の費用をその横に書いた。

複製を安くする道（作っていない）:

1. 王国ごとの容量: `State` を容量の大きさで型を分け（例えば 64 と 256、天井が要る王国だけ 512）、準備が王国の上限で選ぶ。ほとんどの王国は小さい形で動く。型の引数が API 全体に広がる。
2. 後の効果が同じ Duration を数で持つ（前の単位の案 (b)）: 記録は減るが、使用中の鎖は残り、フレームの積みは減らない。
3. 生きている部分だけを写す関数（「後の作業」の「複製と部分の複製」）。`let b = a;` は使えなくなる。

### カードの単位が守ること

1. `RUNS` に行を足す。`pins` は、後の効果を登録するか、場に残す項目を登録するか、札を使うか、別の札として振る舞うなら 1、どれでもなければ 0。別の種類の札の使用中に札を使う（反応として手札から自分を使う、得た時に札を使う）なら、使われる札の分を 1 足す。`plan`、`cont`、`fires`、`starts`、`in_place` は今までどおり。
2. 後の効果が自分の記録を読むなら、その記録をホストとして登録する（`Pending::add` の `host`）。ホストでない後の効果の中の取っ手は、数に落ちれば古くなる。
3. 札を使う札は `Step::Play` の `by` で、使い直す札は `keep` で、使った札と組を作る。1つの記録が2枚を使い直す札を足すなら、`Played::kept` を広げる（`keep` が止まる）。
4. 1段のフレームが 1 を超える札（使った後に手順を残す札）を足すなら、`card_players` と `stack_bound_of` を直す。

### 容量を上げ直す時と、それを見つけるテスト

「X になったら見直す」の X は、どれもテストが見つける。
- カードの単位が `RUNS` に行を足し、ある合法の王国が記録かフレームの上限を超える: テスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が CI で落ちる。直し方は定数2つ（`IN_PLAY_CAP`、`STACK_CAP`）を、測った費用の行（512）まで上げること、または Duration を数で持つことである。大きさの予算（`lib.rs` の `print_sizes` の 11 KiB）もその時に直す。
- 上限の式が変わる（1段のフレームが増える、`pins` が 1 を超える種類、もっと深い種類）: 同じテストが、式を通した最悪の王国で落ちる。今日の札（Royal Carriage を含む）と次の単位の形の行（Duration、`pins` 1）の 11 山の王国は、テスト `every_kingdom_of_today_s_cards_and_the_next_units_rows_fits` が比べる（記録 71、フレーム 56）。
- データが変わる（新しい拡張、枚数の訂正）: CI の `ci/checks/10-cards.sh` が `capacity.py --check` を動かし、`setup.rs` の `WORST` と `BEYOND`（天井を数えるテスト `the_ceiling_of_the_conservative_rule_is_what_capacity_py_reports` が使う表）がデータから数えた値と違えば失敗する。天井と容量は比べない（256 では必ず天井が上になるため）。
- 1局の札の総数が `DECK_CAP` を超える王国: 準備が拒む（`SetupError::Capacity`）。`DECK_CAP` は全部の拡張の上限 771 より大きい（上の節）。符号化の版 1 には 320 枚の限りがあり、`encode::check_setup` が拒む。Way のある対局は、版 1 では Way と脇の札の列がないので `encode::check_setup` が拒んでいた。版 2 は列を持つので拒まない（下の「符号化の版 2 の単位」）。
- 保守的な規則より強い規則（効果を読んで `pins` を決める）に替えれば天井は下がるが、その時は天井のテストと `capacity.py` を替える。

### 確かめたこと

- 対局は変わらない: `selfcheck 2000 200 20261216 1000` と `batch check 5 2000 200 200 20 1` を origin/main（f845ac5）と頭でビルドして比べた。違ったのは時間の行だけで、`maxima` の行も同じだった（`RUNS` は変えていない）。
- 表を全部埋めるテスト（`enter_play_settles_a_record_or_refuses_when_every_record_is_pinned` など）は、Supply の数を足して `IN_PLAY_CAP`（256）の記録を埋める。
- 変異: 前の単位の4行を新しいコードに合わせ、`pinned_hosts_only_on_real_games` を足した。
- 容量を 256 にした後（修正1）: `keep` の使い直しの形と、最悪の王国のテストを足した。`selfcheck` と `batch check` は、修正の最後の木で main の行と突き合わせた（値は PR の本文）。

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
| フレームの積み `STACK_CAP` | 256 | `Steps::flush` が積む前に実行時に確かめ、超えればこの行を名指しして止まる。準備の `stack_bound` は、ループが積むフレームから種類ごとに導く（`setup.rs` の `stack_bound_of`）: 使用の下の 2（財宝なら 3）、使用が開く窓と `Playing`、窓が源を解決する時の窓自身と源のフレーム（王国の種類の `fires` の最大）、フックと続きのフレーム（`RUNS` の `plan` と `cont`）。別の札を使う種類（`Impl::plays_cards`）の札1枚ごとに1段を足す。Throne Room と Vassal は、自分が始めた使用の下に `Resolved` しか残さないからである。基本セットで最も深い王国は 7 + 20 = 27 で、`STACK_CAP` より小さい（テスト `no_kingdom_of_the_base_set_is_refused_for_a_bound`）。256 は、全部の拡張の最悪の王国を保守的な規則で数えた天井 475 の下で、今の札の最悪の王国の 57 の上である。足りなくなる時はテスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が知らせる（「場の記録の容量」の節）。測った値は「基本セットの単位で確かめたこと」にある。試金石の第1群の単位で、使用の外のもう1つの深い所として、ターンの始めの窓が保留効果を解決する所（Action の決定、`SetPhase`、窓、効果のフレーム。`RUNS` の `starts`、Caravan の引きとシャッフルで 2）を足した。3 + 2 = 5 は財宝の使用の 5 と等しく、上限を決めない。 |
| 窓の使用済み | 64 + 8 ビット | 溢れない。手札と場の札は `Slot` ごと、ランドスケープは番号ごと。酒場の札と保留効果は印を使わない（マットの枚数と項目の数で消える）。 |
| 1つのフレーム | 16 バイト | コンパイル時の確認。実測 15 バイト（`print_sizes`）。 |
| 1つのフックの手順 `Steps` | 上限なし | 32 個まで状態の外の固定の場所に、それを超えるとヒープに移る（`STEPS_INLINE`）。複製されない。テスト `plan_runs_in_written_order` が 35 個で順を確かめる。本当の上限は上のフレームの積み。 |
| 保留効果 `PENDING_CAP` | 24 | 同じ値（プレイヤー、タイミング、寿命、フレーム）は1項目にまとめ、数を数える（`u16`）。`later` のフレームは大きさ 0 とコンパイル時に確かめる。準備の `pending_bound` は、王国の種類の `later` の変種の数（`frames!` が数える `Impl::later_frames`）にプレイヤーの数を掛ける。基本セットで `later` を持つのは Merchant だけで、Merchant のある王国では 2、ない王国では 0。試金石の第1群の単位で、Caravan の `later` が 1 つ加わった。場に残すだけの項目は、どのカードが登録しても（プレイヤー、ターンの始め、次のターン、フレームなし）の同じ値なので、プレイヤーごとに1項目にまとまり、それを登録する種類（`RUNS` の `holds`、Outpost）のある王国ではプレイヤーの数だけ足す。Merchant、Caravan、Outpost のある王国で 6。Boon、ランドスケープ、State は、それを受け入れる単位が足す。 |
| 場に残す理由 `Played::keeps` | 64 ビット | 溢れない。場の記録の集合なので、場の記録 64 と同じだけ持てる。何枚の Royal Carriage が同じ札を使い直しても入る。 |
| 予約された追加ターン `ExtraTurns::queue` | 4 項目 | 下の「追加ターンの列」。満杯なら `dropped` に数え、そのターンは取らない。panic しない。項目は数を持たない（2023 年のエラッタの回）。 |
| 山札の位置 `DECK_CAP` | 1024 | 準備で、対局の総枚数がこれを超えたら拒否（`Zones::new` が `None` を返す）。1人の山札は総枚数を超えない。上限の山札に札を入れる移動は何もしない（テスト `a_full_deck_refuses_every_move_into_it`）。準備が受け入れる王国の総枚数は最大 270 と測った（基本の山 150、初期の山札 20、王国の山 100。基本セットの単位の自己検査の `cards_in_game=270`）。M1 の全部のカードの最大は `capacity.py` の `deck_bound` が数える（771、上の節）。 |
| 場の記録 `IN_PLAY_CAP` | 256 | 準備の `pinned_bound` は、使用中の1枚の 1 に、種類ごとの `pins`（`RUNS` の列）と山の枚数の積を足す。記録が区別を要るのは、使用中、別の札として振る舞う、保留効果のホスト、ホストか使用中の札を直接使った札のどれかの間だけで（`Zones::pinned`、下の「場の記録の容量」の節）、固定された記録はどれも1枚の札なので、`pins` は 0 か 1。Caravan と Outpost はホストである間、Throne Room、Vassal、Band of Misfits は使用中か、ホストを使って残る間、自分だけを固定する（1）。使用中の記録は入れ子の使用の1本の鎖で、`pins` が 0 の札は札を使わないので、鎖にはその一番内側の1枚だけが入り、最初の 1 に入る。受け入れる 32 種で最も大きい王国（Throne Room、Vassal、Caravan、Outpost、Band of Misfits、Royal Carriage）は 61（`each_copy_pins_the_records_of_its_row`）。札を使う札と Duration の形の行（`pins` 1）を足した 11 山の王国はどれも 71 以下（`every_kingdom_of_today_s_cards_and_the_next_units_rows_fits`）。上限では、もう区別の要らない記録を数に落とす。落とせる記録がなければ、`enter_play` は何もせず `None` を返す（テスト `enter_play_settles_a_record_or_refuses_when_every_record_is_pinned`、`a_player_and_its_card_settle_once_neither_is_busy_or_a_host`）。準備の上限は `IN_PLAY_CAP` 以下なので、固定された記録は入る札を除いて `IN_PLAY_CAP` − 1 以下で、記録が全部生きていても、どれかを数に落とせる。決定から使う Action はいつも場に出る（テスト `an_action_played_from_the_decision_always_finds_an_in_play_record`）。256 は、全部の拡張の最悪の王国を保守的な規則で数えた天井 471 の下で、今の札の最悪の王国の 61 の上である。足りなくなる時はテスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が知らせる（「場の記録の容量」の節）。 |
| 長く脇に置く記録 | 4 | ルールから。Mouse の札 1 と Inheritance（1人1回）2。満杯なら `Move::Inherit` は何もしない（テスト `inherit_refuses_when_the_kept_aside_records_are_full`）。 |
| Inheritance の Estate の使用の鎖 | 準備で拒否 | Inheritance のある王国では、`stack_bound` が、脇の札になりうる札（王国の Command でも Duration でもない 4 コイン以下の Action）か Way の札が札を使う時は Estate 14 枚（山 8 と初期の 3 ずつ）の1枚ごとに3段、そうでなければ2段を足し、`pinned_bound` は前の場合に 14 を足す（`Kingdom::heir_levels`）。11 山の最も深い王国で 67 が 109、Way に Vassal を置くと 289 で `STACK_CAP` を超え、準備が拒む（下の「Inheritance の単位」）。 |
| 表向きの脇の群 | 数で持つ | 溢れない。1人に同時に開く群は1つという仮定（M1 の Library、Bandit、War、Famine）。 |
| このターンの使用の数 `Turn::played` | 255 で止まる | 読む側は「初めての使用か」だけを見るので、止まっても答えは変わらない。 |
| `PlayRef::gen`、`InPlay::next_seq` | `u8` で巡回 | panic しない。1つの記録が 256 回使い回されると、古い参照が一致しうる。後の作業。 |

追加ターンの列。M1 で追加ターンを与えるのは Outpost と Possession だけである。1ターンに得た追加ターンは、ターンが終わった時に、Outpost のターン、Possession のターンの順で列の最後に入る。2023 年のエラッタの後は、1ターンに得る追加ターンは種類ごとに1つで、項目は数を持たない。取る時は、直前のターンのプレイヤーの項目を予約された順に、次に相手の項目を見て、3回続けてのターンになる Outpost のターンと、2回続けての追加ターンになる Possession のターンを外して次に進む。この手順を、2人、各ターンに Outpost を 0 回から 2 回使い、Possession を使うか使わないか、という型にして、エンジンの `ExtraTurns` そのものを動かしながら、たどり着く「ターンとターンの間」を幅優先で全部調べる単体テストを書いた（`turn.rs` の `the_queue_takes_the_turn_the_page_s_rule_takes`。状態は有限なので、ターンの数で切らない）。最も長い列は 3 項目で、容量の 4 に届かず、`dropped` は 0 である。前の版の型（Possession を 0 から 4 回、30 ターンまで）も最長 3 だった。型に入れていないこと（後の拡張の追加ターン、ゲームの終わり、3人以上）は調べていない。

B が上限に届かせた最小の状態が、今どうなるか。どれも設計の意図で、動かしていない。

- 保留効果 25 個（10 枚の Caravan を 10 枚の Throne Room で2回ずつ、5 枚の Band of Misfits が Supply の Caravan を使う。後の5枚は、現行の文面では起きない。2025 年 2 月のエラッタのページによる。旧い文面の見積りとして残す）: 25 個は全部同じ値なので、数 25 の1項目になる設計である。同じ値の Caravan の項目がまとまることは、試金石の第1群の単位で動かした（テスト `two_caravans_draw_two_cards_next_turn_one_at_a_time`、`throne_room_on_caravan_stays_with_it_and_draws_two_next_turn`）。Band of Misfits は動かしていない。
- 追加ターン（Possession を Throne Room で重ねる）: 2023 年のエラッタで、重ねても Possession のターンは1つである。別のターンに予約されたものは、直前のターンのプレイヤーのものから行う（`ExtraTurns::take`、[turn-structure.md](../rules/turn-structure.md) の手順 1.2）。Q-0011 のユーザーの回答は予約された順だが、エンジンはそれに従わず、2つの wiki のページの決まりに従う。違いの最小の例は Q-0011 にある。
- 山札の上の既知の札 17 枚（Bureaucrat を 17 回、引かずに）: 山札の位置の列に 17 個の分かった位置が積まれる設計である。列は総枚数まで持てる。
- 手放せない場の記録: B の計算では、前の `pinned_bound` の式は M1 の正しい王国で 64 を超える。試金石の第1群の単位で、式を種類ごとの `pins` の和に決め直した（容量の表の場の記録の行）。受け入れる 30 種の最も深い王国で 51 である。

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
| 9 | Outpost は、そのターンに初めて使い、前のターンが他人のものの時だけ。次の手札は3枚 | 確認。案 B の「3連続でない」は違った。2023 年のエラッタで、次の手札はいつも3枚になり、条件は3回続けてのターンにならないことに変わった（日本語のドミニオン wiki の、追加ターンに関する 2023 年のエラッタのページ、ユーザーが提供） | Seaside2nd p.5 | `Turn` に `outpost_played` と `previous_was_mine`。2023 年のエラッタの回の節 |
| 10 | Possession: 所有者が決定、所有者は札を見る、獲得は所有者の捨て札（行き先にかかわらず）、廃棄は脇に置き Clean-up 後に戻す、Attack は所有者に当たる、追加ターンは今のターンの後、同じターンなら Outpost が先、重ねて使える、追加ターンは同点の判定に数えない | 確認。行き先の上書きは案 B になかった。重ねて使えることは、2023 年のエラッタで変わった（1ターンに1つ、同じ人の2回続けての追加ターンにはならない。日本語のドミニオン wiki の Possession のページ、ユーザーが提供） | Dominion-Alchemy-Rules p.5–6 | F7。`TurnKind::Possessed`、`Tokens::normal_turns`。2023 年のエラッタの回の節 |
| 11 | 酒場マットの札は場にない。呼ぶと場に出る | 確認 | Dominion-Adventures-Rules p.5 | `Live::Tavern` |
| 12 | Royal Carriage は、場に残っている Action の解決の直後に呼ぶ。複数を同じ Action に使える。Duration を使い直すと残る | 確認 | Dominion-Adventures-Rules p.14–15 | `When::ActionResolved`、`Plan::replay` |
| 13 | Inheritance は Command でも Duration でもない Action（4 コイン以下、Potion と Debt なし、勝利点の Action も可）。買った人のターンに全部の Estate が Command の Action になり、脇の札を置いたまま使う | 改めた。AD p.17 の「勝利点でない」「自分の Estate だけ」は旧い規則 | `docs/rules/cards/adventures.md` の Inheritance | G6 の `types_of`、`Step::PlayAside` |
| 14 | Event は Buy を使う。Event を買った後は財宝を出せない | 確認 | Dominion-Adventures-Rules p.5 | `Turn::bought` |
| 15 | Night フェイズは Buy の後 | 確認 | Dominion-Nocturne-Rules p.3 | `Phase::Night` |
| 16 | Heirloom は初期の Copper を置き換える | 確認 | Dominion-Nocturne-Rules p.2–3 | 準備 |
| 17 | 「他の各プレイヤーが次の Hex を受ける」は1枚の Hex に全員が従う | 確認。案 B は犠牲者ごとに Hex を引いていた | Dominion-Nocturne-Rules p.3 | `Step::HexOthers` |
| 18 | Boon、Hex、State はカードではない | 確認 | Dominion-Nocturne-Rules p.3 | 区画の種類を使わない |
| 19 | Druid の3つの Boon は準備で表向きにし、山から外す | 確認 | Dominion-Nocturne-Rules p.6 | `FateDecks::druid` |
| 20 | Way で Duration を使うと、自分の能力で使った時だけ残る。Mouse は脇の札を脇に置いたまま使い、それは動けない | 確認 | Dominion-Menagerie-Rules p.3、p.14 | `This::Aside` |
| 21 | Trait は王国の Action か財宝の山に1つ。Cheap は 1 コイン下げ、0 未満にしない。Reckless は1回の使用で指示を2回たどり、場から捨てる時に山へ戻す | 確認。案 B は Reckless を「2回使う」としていた | DomPlunder p.3–4、p.7–8 | F2 |
| 22 | Band of Misfits は Supply の札を Supply に置いたまま使い、それは場にない。Command は選べない。Band of Misfits はその札が残る間残る（旧い文面。2025 年 2 月のエラッタのページは、現行の文面で持続カードを選べなくした。Supply の Throne Room が手札の Duration を使う時は残らない: Q-0020 のユーザーの答え B。単位 2 で作った） | 確認。案 B は「その札になる」としていた | Dominion-Rules-DarkAges p.5 | F1 |
| 23 | Overlord は使うたびに、Command でも Duration でもない 5 コイン以下（Potion と Debt なし）の Supply の Action を置いたまま使う。p.10 の「なる」規則は 2019 年のエラッタで置き換わった | 確認（ユーザーが提供したページ） | Q-0007（Overlord のページ、2019 年と 2025 年 2 月のエラッタのページ） | `play_supply`、`overlord.rs` の `eligible` |
| 24 | Debt があると購入できない。1 コインで1つ返し、Buy を使わない。自分のターンのどの決定でも返せる | 確認（返せる時は Q-0021 のユーザーの答え B） | Dominion-Empires-Rules p.4、2024 年のエラッタのページ | `offers_debt`、`Choice::PAY_DEBT` |
| 25 | Potion を含むコストの比べ方 | 確認 | Dominion-Alchemy-Rules p.2 | `Cost::le` |
| 26 | 「より安い」と Debt の比べ方: 部分ごとに比べ、どれも小さくなく1つが大きい時だけ大きい | 確認 | Dominion-Empires-Rules p.4 | Q-0008、`Cost::le`、`Cost::lt` |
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
| 39 | Outpost と Possession を同じターンに使うと Outpost のターンが先。別のターンに予約されたものの間の順 | 前半は確認、後半は見つからない。後半は 2026-12-16 にユーザーが答えた（予約された順）。エンジンは回答でなく、直前のターンのプレイヤーのものから行う2つの wiki のページの決まりに従い、違いをユーザーに確かめている | Dominion-Alchemy-Rules p.5 | `ExtraTurns` の列。Q-0011 |
| 40 | 2面の State は1枚で、面を変える。Deluded と Envious は効いた時に返す。Miserable は終わりに 2 点、Twice Miserable は 4 点を失う | 確認 | Dominion-Nocturne-Rules p.3、p.10、p.11 | `take_state` が裏の面を外す。`return_state`。State の `SCORE` |
| 41 | 3つの Boon は、そのターンの Clean-up まで受けた人の前に残る | 確認 | Dominion-Nocturne-Rules p.3 | `Behavior::KEEP_UNTIL_CLEANUP` |

まとめると、41 項目のうち、ルールブックで確かめたものが 37 ある（31 は第1回、32 から 41 は第2回の直しで足した）。そのうち 8 項目（1、3、9、10、13、17、21、22）は案の仮定と、4 項目（2、32、33、34）は前の回の設計と食い違い、設計を変えた。37 はルールブックが統括の裁定と食い違い、裁定に従って報告した。一部だけ確かめ、残りが見つからないものが 3（5、23、39）、見つからないものが 1（26）である。見つからない部分は [docs/rules/open-questions.md](../rules/open-questions.md) の Q-0005、Q-0007、Q-0008、Q-0011 にした。

カードの単位で決める細部（ここでは決めない）: 2025 年のルールで、持続カードか、それを再使用した札がターンの終わりに場にない時に、使用時効果を失うこと（2025 年 2 月のエラッタのページ。持続カードを使う札を重ねた時の、再使用した分だけを失うことを含む。ページから読んだことで、作っていない）。Vassal で使う札がシャッフルで動いた場合。Sentry の2枚の捨ては1枚ずつの捨てで、それぞれ公開になる（何枚かを一度に捨てる扱いにするかは Q-0009 の答えで決める）。Cursed Gold 以外の財宝の自動の可否。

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
- Possession の所有者に見えるもの（B の指摘）: 「所有者は所有された人が見るものを見る」を字のとおりに取ると、所有者は相手の捨て札の中身と、相手だけが見た山札の上を知ってしまう。Dominion-Alchemy-Rules の PDF 5 ページ目はそのターンに見るカードとカードの効果で見るものを、Dominion2nd の PDF 9 ページ目は捨て札を調べないことを言う。所有者はそのターンの Clean-up で相手の次の手札を見るので、その後の `hand_seen` は手札全部になる。`Vis::Owner` は操る人にも数える。Q-0010 にした。2026-12-16 にユーザーが選択肢 A と答えた。
- 再生（B の指摘）: G5 の別の乱数だけではサイトのログを再生できない。観測の単位で、抜けた結果は札のない出来事として位置を残す形にした（`Event::Drew { card: None }`）。相手がログに出ない札を後で使った時点で、`Script` は `Mismatch::Draw` を記録する。ログを読む道具が、後の公開の出来事から隠れた引きを埋め戻し、最後まで見えない札だけに別の乱数を使う必要がある。見る、公開する、山札から捨てる時の `Chance::card` の呼び出しも、ログの別の動詞と対応させる。
- 一人のプレイヤーが見てよいログ（PR 17 の3回目のレビュー）: この版は定義しない。履歴をモデルに渡す単位、またはサイトのログと合わせる単位が、相手の決定点での選択を持たず、私的な答えが示す札の名前を持たない形を定義し、「ログと再生」の最初の項の組で確かめる。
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
- Fear の `receive` の種別の確かめ（PR 45 の2回目のレビュー）: 買った人のターンには、手札の Estate が Action なので、5枚以上の手札が Estate と勝利点だけでも捨てる札を尋ねる。Hex の受け取り（`Step::ReceiveHex`）を動かす単位で、この確かめのテストと変異の行を足す。
- Royal Carriage の呼び出しの記録が、Vassal が申し出ずに終わったことを公開の捨て札から読み、上の2つの Vassal の形と `window_two` の形を解くのは、記録を作り直す後の単位の仕事である（PR 45 の2回目のレビュー）。
- Inheritance の選ぶ札の条件 `in_supply`（PR 45 のレビュー）: Supply の外の札で条件に合うものが今はないので、テストがない。Supply の外に 4 コイン以下の Command でも Duration でもない Action を置く単位で、テストを足す。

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
| `Zones` | 1,839 | 2,547 | 3,380 | 3,364 |
| `Own` | 474 | 620 | 900 | 894 |
| `InPlay` | 481 | 945 | 1,217 | 1,215 |
| `PendingEffect` | 16 | 24 | 32 | 28 |
| `Observation` | 2,926 | 4,744 | 5,920 | 5,866 |

案 B の値は審査役の報告（`.orchestrate/dominion-engine/reports/m1-arch-judge.md`、リポジトリの外）から、第0回と第1回の値はそれぞれの回の設計文書から取った。今の値の内訳は `Deck` 386、`Played` 17、`Pending` 674、`Stack` 1,345、`KindTable` 192、`Turn` 80、`ExtraTurns` 12、`Step` 9。第1回からの変化は、種類の上限を 63 にした分（`Counts` が 1 バイトずつ小さい）、`HostSet` をバイトの配列にして揃えの詰め物がなくなった分（`PendingEffect` 32 から 28）、追加ターンを列にした分（4 から 16）である。実行のループの単位で、`KindTable` に2つの印（窓の候補を数えるかと、Night フェイズの決定を置くか）を足し、190 から 192 になった。観測の単位で、`Observation` に、相手の手札と捨て札の隠れた枚数（2 バイトずつ）と、自分の山札の見ていない位置の種類ごとの枚数（63 バイト）を足し、5,796 から 5,864 になった。基本セットの単位で、`Turn` に2つの印（このターンに決定を返したかと、このターンの最初の決定を返すか、A1）を足し、`Turn` が 78 から 80、`State` が 5,732 から 5,734 になった。2つの単位を合わせた木で、`Observation` は 5,866 である（`State` の2バイトの分）。試金石の第1群の単位で、プレイヤーごとの区画に、最後に引いた札を誰が見たか（`Own::drawn_seen`、1 バイト）を足し、`Own` が 892 から 894（詰め物を含む）、`State` が 5,734 から 5,738、`Observation` が 5,866 から 5,870 になった。2023 年のエラッタの回で追加ターンの項目が数を持たなくなり、`ExtraTurns` が 16 から 12 になったので、`State` は 5,734、`Observation` は 5,866 に戻った（PR 21 のレビュー A の測定と、レビューの後の回の `cargo test --locked --lib print_sizes -- --nocapture` の出力 `State 5734`、`Zones 3364`、`Own 894`、`ExtraTurns 12`、`Observation 5866`）。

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

## Way of the Mouse の単位

ブランチ `m1/way-of-the-mouse` で、試金石の8つ目の Way of the Mouse を動かした。決まりは上の「M1 が動かす仕組みの通し」の Way of the Mouse の項。ここには、ログ、観測、容量、確かめを書く。

- ログと読み: 脇の札の使用は `view::Play::Aside` で、`Step::PlayAside` が書く。Way に使った札の `Play::Entered`（または `Again`、`Supply`）の直後に来るので、「使った、続いて脇で使った」が Way の使用と読める。観測の確かめ（`obscheck.rs`）の動詞は `PLAY_ASIDE`（「play aside」）。
- `forgotten` の決まり: 脇の札は対局の間ずっと公開で、Duration でなく、動かない。そのため使用の後に観測に残るのは、そのターンの使用の数（`Turn::played`）だけである。`PLAY_SUPPLY` と同じく、同じステップの中で後にターンの始めの印が来る時だけ落とす。Way で使った Duration が残るかどうかは、その札自身の `PLAY` と `visible` が読み分ける。テスト `a_play_aside_followed_by_the_next_turn_s_start_is_forgotten`（読みは違い、観測は同じ、`Apart::Forgotten`）。
- 観測: `Landscapes`（Way と脇の札の種類）は公開で、観測の状態がそのまま持つ。脇の札は持ち主のない長く脇に置く記録で、読み手は `Observation::mouse()`。符号化（版 1）には、Way があるか、脇の札が何かを書く列がなく、`encode::check_setup` が Way のある対局を拒んでいた。版 2（m1-encoding-v2）は列 `landscapes` と `mouse` を足し、拒否をやめた（下の「符号化の版 2 の単位」）。
- 容量: Way の選択は `Playing` の場所に立つので、フレームを増やさない。Way を使った使用は自分の指示で使用を入れ子にせず、脇の札の使用1段（その `Resolved`）だけを入れ子にする。脇の札が札を使わない時、`stack_bound` は1足す。Vassal の時は、王国の Action の札の1枚ごとに2段（Band of Misfits と Overlord は3段）で、`pinned_bound` は Action の札1枚ごとに少なくとも1。11 山（Band of Misfits、Overlord、Throne Room、Royal Carriage、Bandit、Sentry、Harbinger、Library、Artisan、Mine、Remodel）で、Way なし 67 フレーム、41 記録。Village を脇に置くと 68、41。Vassal を脇に置くと 247 フレーム（`STACK_CAP` 256）、111 記録（`IN_PLAY_CAP` 256）。保留効果の上限は脇の札の種類も数える（Merchant なら1人1つ）。テスト `the_worst_kingdom_with_the_way_fits`。`State` の大きさは変わらない。
- 確かめ: 自己検査の新しいプール 34（`WAY_POOL`、33 枚と Way of the Mouse）。王国の約半分に Way が入り、脇の札は、プールの札のうち準備が受け入れるものから一様に選ぶ（`random_kingdom_of`、種は対局の種）。プール 26 と 29 から 33 は、前と同じ王国を引く。自己検査は Way の選択を1回の脇の札の使用として数え、エンジンの数と比べる。Royal Carriage の呼び出しの記録（`Resolving`）は、Way の選択とその答え（どちらも公開）をたどる。記録を持つ使用は、始まる時に Way の選択を1回ずつ尋ね、脇の札の使用は尋ねない。そこで Way の選択は、まだ始まっていない使用を持つ一番上の記録の次の使用を始め、その上の使用は終わっている。Way を選んだ使用は自分の選択を尋ねず（Throne Room、Band of Misfits、Overlord、Vassal）、Royal Carriage と Ratcatcher は場に残って、終わりが窓になる。札の指示を選ぶと、場に残っていた Royal Carriage と Ratcatcher はマットに移り、それをした使い直しは対象を場から出す。脇の札は Supply にないので、その種類の札が尋ねたら脇の札の使用で、記録を持たない。プール 34、`selfcheck 20000 2000 1 1000 34` で、分からない呼び出しは、前の記録で Uniform 527（2,805 のうち）、Greedy 3,863（17,835 のうち）、今の記録で 0（2,805 のうち）と 1（17,821 のうち）。残る1つは Way のない対局の、PR 32 のレビューの形（Throne Room が Vassal を使う）である。CI の大きさ（`selfcheck 2000 200 1 1000`、Way なし）では前と同じく 0。記録がたどった所で、エンジンの誤りが1つ見つかった: Way で場に残った Royal Carriage か Ratcatcher が使い直しで札の指示に従ってマットに移った後も、呼び出された窓がもう一度開き、マットのほかの Carriage を呼べた（Dominion-Adventures-Rules の PDF 14 ページ目は、場にある Action だけを使い直す）。今は、対象が場を離れた `ActionResolved` の窓は源を出さない（`Window::sources`、テスト `a_replay_that_moves_the_card_to_the_mat_closes_its_window`）。書き間違いの植え込み（コミットしない写し、同じ実行）: 「使い直しの中の脇の札の使用を数えない」は Uniform 372、Greedy 1,536 の不変条件の失敗で落ちた（その使用は Way の選択の手で起きるので、前の記録でも同じ数で落ちた）。「Way の選択の後の使い直しで札を2回数える」は今の記録で 381 と 1,719、前の記録で 25 と 514 だった。書き間違いの行 `aside_play_uncounted_in_a_replay`（Way の生成のテストが拒む）、`window_open_after_the_card_left_play`、`check_setup_accepts_a_way` を足した。シナリオの生成（`the_way_kit_s_random_turns_agree_with_the_engine`）は、脇の札が Ratcatcher、Moat、Merchant、Vassal、Village のターンを作り、Supply の札への Way、Royal Carriage の使い直しへの Way、操られたターンの Way、脇の Vassal の使用、Throne Room で2通りに使った Caravan、Way だけで使った Caravan に届き、Caravan が残る数を独立に数えて比べる。
- Python: `Game(...)` は王国の札の名前だけを受け取り、ランドスケープと脇の札を渡す引数がない。Way のある対局は Python から作れない。

## Inheritance の単位

ブランチ `m1/inheritance` で、試金石の9つ目の Event Inheritance を動かした。決まりは上の「M1 が動かす仕組みの通し」の Inheritance の項と、`docs/rules/cards/adventures.md` の Inheritance の節。ここには、種別の読み手、ログ、観測、容量、確かめを書く。

- 種別の読み手: `State::types_of(slot)` が、カードの種別を答える1か所である。前の `types_of(slot, Whose)` と `behavior_of` は、持ち主の Estate が受け継いだ札の種別と能力を得る旧い規則（AD p.17）を実装していたので消した。今の形は、手番のプレイヤー（操られたターンは操られた人）が Inheritance を買っていれば、どこにある Estate にも Action と Command を足し、対局が終わった後は足さない。読み手は全部この関数を通る。行動のフェイズの合法手（`ActionPhase`）、財宝の答えと「まとめて出す」、購入の `NoActionBuys`、Night、Royal Carriage の窓の Action の確かめ、`DiscardAside` の種別、Attack の窓、`offers_way`、Throne Room、Vassal、Library、Bureaucrat（Victory）、Bandit、Mine、Band of Misfits と Overlord と Inheritance の Supply の札、Fear、Pooka、The Earth's Gift、Locusts、観測の引いた札の確かめ（`DrawnFields`、`observe.rs` の `Hidden`）。印刷の種別（`info(id).types`）を読む所は、どれも Estate の札についての問いではない。準備の王国の確かめ（山の問いなので、Estate の山は Action の山でない）、ランドスケープの種別（Way、Event）、Night の有無、自己検査の Duration と財宝の数え方（Estate は Duration でも財宝でもない）、テストの札の絞り込み。対局の終わりの得点は `SCORE` で、種別を読まない。能力は `State::behavior` だけで、Estate は脇の札のトリガーも Duration の判定も持たない（テスト `an_estate_does_not_react_as_its_set_aside_moat`）。
- 購入: `BuyAnswer::Event` は `Choice::Card(INHERITANCE)` で、方策の出力は 792 のまま。Event のない対局の決定は前と同じである（下のプール 26 と 29 から 34 の比べ）。
- ログと読み: 購入は `Entry::Bought { player, event }`（公開）、脇に置く札は `Verb::Inherit`（公開、札の名前）、Estate の使用は `Play::Entered`、脇の札の使用は `Play::Aside` で、Way of the Mouse と同じ組である。観測の確かめの読みは、購入に `BOUGHT`（「buy an Event」）、脇に置く札に `INHERIT`、脇の札の使用に `PLAY_ASIDE` を書く（テスト `the_purchase_and_the_card_under_the_token_are_read_and_logged_for_both_players`、`every_way_of_playing_a_card_is_read_with_its_case_as_the_log_holds_it` の Estate の場合）。`forgotten` に決まりは足していない。購入と脇の札は対局の間ずっと観測に残る（下）。Estate の脇の札の使用は、Way の脇の札の使用と同じく何も動かさず、使用の数だけを残すので、`PLAY_ASIDE` の今の決まり（同じステップの後にターンの始めの印が来る時だけ落とす）がそのまま当てはまる。
- 観測: 各プレイヤーが買ったか、トークンの下の札は何かは、両者に見える（`Observation::inherited`）。脇の札は持ち主のある長く脇に置く記録で、どの区画にもない。観測の確かめは、それを札の数え合わせに入れる。符号化（版 1）には、購入とトークンの下の札を書く列がなく、`encode::check_setup` が Inheritance のある対局を拒んでいた。版 2（m1-encoding-v2）は列 `inherited_bought` と `inherited_card` を足し、拒否をやめた（下の「符号化の版 2 の単位」）。
- 容量: Estate の `RUNS` の `plan` は 1（脇の札の使用）。`Kingdom::heir_levels` が、Inheritance のある王国の `stack_bound` に、脇の札になりうる札か Way の札が札を使う時は Estate 14 枚の1枚ごとに3段（Estate、脇の札の使用、Way の札の使用）、そうでなければ2段を足す。`pinned_bound` は前の場合に 14 を足す。`card_players` は王国の山だけを数え、Estate は `heir_levels` が数える。11 山（Band of Misfits、Overlord、Throne Room、Royal Carriage、Bandit、Sentry、Harbinger、Library、Artisan、Mine、Remodel）で、Event なし 67 フレーム、41 記録、Event あり 109、55、Way に Village を置くと 110、55、Vassal を置くと 289、125 で、準備が `SetupError::Capacity`（フレームの積み）で拒む（テスト `inheritance_bounds_and_the_kingdoms_setup_refuses`）。プール 35 の王国 20,000 に Event を足すと、411 が拒まれ、どれも Way に Vassal を置いた王国である。自己検査は、Event が上限を超えさせる王国では Event を引かない。上限は上げていない。`State` の大きさは前と同じ（`cargo test --release --locked --lib print_sizes -- --nocapture` は main でもこの枝でも `State 11318`）。
- 確かめ: 自己検査の新しいプール 35（`EVENT_POOL`、プール 34 と Inheritance）。王国の約半分に Event が入り、Way の引きの後に、別に引く（`with_ways`）。プール 26 と 29 から 34 は前と同じ王国を引き、CI の大きさの `selfcheck` と `obscheck` の出力は main と `seconds` の行のほかは同じだった。自己検査の独立の記録は、Estate の使用ごとに、使ったプレイヤーのトークンの下の札（公開）を1回数える。Way のある対局では、Estate の Way の選択の答えがどちらを使うかを決める。呼び出しの記録（`Resolving`）は、トークンの下の札の種類が尋ねた時、それが一番上の、終わっていないかもしれない Estate の使用の中だと置き、Throne Room と Vassal の自分の尋ね方と同じく、使用ごとに1回までとして数を絞る。尋ね終えた Estate の使用（尋ねた回数が使用の回数に達した記録）は、尋ねた札ではない。Throne Room は Way に渡さない使用ごとに必ず1回選ぶので、Estate の上に選び残しのある Throne Room の記録があれば、尋ねたのはその記録である。分からないとするのは、脇の札が Vassal で、申し出の残る Vassal の記録が Estate の上にあるか、Estate の下（解決中と分かる最初の記録まで）にある時である。Vassal は捨てた札が Action でなければ申し出ずに終わる。その札は捨て札に公開されるが、記録は捨て札を読まない（決定と答えと、マットと場だけを読む）ので、Vassal が申し出ずに終わったことが分からない（2つの Vassal の記録の時と同じ）。上の形は直しの回で書いた形、下の形は PR 45 の2回目のレビューが見つけた形で、直しの2回目の前は、Estate の記録で探すのを止めて Estate の使用を答え、エンジンの尋ねた札（場の Vassal）と違っても何も言わなかった。どちらの形も、テスト `vassal_shapes_the_record_cannot_tell_count_the_known_plays` が、決めた答えから分かる使用の数（上の形: Throne Room 1、Estate 2、Vassal 3、Village 1。下の形: Throne Room 1、Estate 1、Vassal 3、Village 1）をエンジンの数と比べる。記録は失われるので、記録との比べ合いには頼らない。植え込み（コミットしない写し）「Vassal が使う札（Village）の使用をエンジンが1回少なく数える」は、このテストを手順ごとの比べ合い（`Village played 0 times, counted 1`）で落とし、その比べ合いも外すと、数の確かめ（`[1, 2, 3, 0]` と `[1, 2, 3, 1]`）で落とした。下の形の記録の並びでの `heir_ask` は `heir_ask_is_unsure_with_a_vassal_record_below_the_estate` が確かめ、変異の行 `heir_ask_ignores_a_vassal_below_the_estate` を足した。もう一つの限界は、2つの窓のどちらの話か分からない `window_two` の失いで、手札の Estate の脇の Throne Room が Vassal を選ぶ形である。これは Estate の使用ではない前からの形（Throne Room が Vassal を使う）と同じ限界である。測った回数（PR 45 の2回目のレビュー、プール 35）: 上の形は 140,000 局で 15 回、どの手番にも後の Carriage の呼び出しがなかった。下の形は、種 20262081 と 20261222 でそれぞれ 40,000 局に1回（種 1 と 7 では 0 回）。Estate の形の `window_two` の失いは 140,000 局で1回で、その後に分からない呼び出しが少なくとも1つあった。6f907da の上のコーディネーターの実行 `selfcheck 100000 2000 20261219 1000 35` では、分からない呼び出しは 13,749 のうち 1 と 89,546 のうち 9、プール 34 では 0 と 0 だった。直しの2回目の前後で、`selfcheck 20000 2000 SEED 1000 35` の分からない呼び出しは変わらなかった: 種 1 は前後とも 0（2,603 のうち）と 0（17,489 のうち）、種 20262081 は前後とも 0（2,849 のうち）と 2（18,157 のうち）。失敗は 0。PR 45 のレビューの直しの回までは、Estate の上に同じ種類の記録があればいつも分からないとしていて、脇の Throne Room が手札の Throne Room を選んだ後、その Throne Room の選択で記録を失い、Royal Carriage の呼び出しが分からなくなっていた（プール 35、20,000 対局、種 1、7、20261219 の Greedy で 1、3、2）。購入は、対局の終わりに、各プレイヤーが選んだ回数とトークンを比べる。終わりの札の数は、区画ごとに数え、トークンの下の札を持ち主の札として足し、`Zones::owned` と比べる。`selfcheck 20000 2000 1 1000 35` は失敗 0。Event の入った対局は 9,830、購入は Uniform 429、Greedy 13,156（選べる札がなかったのは 0 と 4）、Estate の使用は 2,221 と 133,101。分からない呼び出しは、直しの回の後、種 1 で 0（2,603 のうち）と 0（17,489 のうち）、種 7 で 0（2,801）と 0（17,754）、種 20261219 で 0（2,507）と 0（17,502）。プール 34 の種 1 は main と同じ 0 と 1 で、Inheritance の入らない対局の形である。`obscheck 3000 5 12000 20261996 1000 35` は失敗 0。書き間違いの植え込み（コミットしない写し）: 「Royal Carriage の使い直しの中で、Estate の脇の札の使用を数えない」は、プール 35 の `selfcheck 20000 0 1 1000 35` で Uniform 10、Greedy 612 の不変条件の失敗で落ちた。シナリオの生成（`the_inheritance_kit_s_random_turns_agree_with_the_engine`）は、選べる札のない購入、手札、Throne Room、Royal Carriage、Vassal からの Estate の使用、買った人の操られたターンの Estate と、操る人の自分のターンの Estate、脇の札が Moat、Vassal、Throne Room、Village、Militia、Band of Misfits と Overlord が Estate を選べないこと、Way のある対局に届き、どの手順でも使用の数を比べ、分からない呼び出しを許さない。直しの回で、脇の Throne Room が手札の Throne Room か Band of Misfits（Supply の Throne Room を使う）を選ぶ手番と、Throne Room が Estate を使い、その使用の中で Throne Room を選ぶ手番の 10 個を足した（`a_throne_room_s_pick_above_an_estate_keeps_the_record`）。植え込み「脇の Throne Room が選んだ Throne Room の使用をエンジンが1回少なく数える」は、このテストで落ち、プール 35 の `selfcheck 20000 2000 1 1000 35` で Uniform 82、Greedy 313 の失敗で落ちた（この植え込みは Way の脇の Throne Room にも効く）。
- 読み手ごとのテスト（PR 45 の直しの回）: 読み手1か所ずつ、コミットしない写しで印刷の種別を読ませ、`cargo test --locked --lib` を動かした。落ちたテストか、足したテスト（Inheritance のカードのファイル、変異の行も足した）か、Estate が結果を変えない理由を書く。

| 読み手 | 植え込みを捕まえたもの |
|---|---|
| 行動のフェイズの合法手 | Inheritance のテスト 7 個を含む 11 個 |
| Royal Carriage の窓の Action の確かめ | `royal_carriage_replays_an_estate`、kit |
| `offers_way` | `an_estate_asks_the_way_and_its_set_aside_card_does_not`、`selfcheck_runs_clean_with_the_event`、kit |
| Throne Room | `throne_room_plays_an_estate_twice`、`a_throne_room_s_pick_above_an_estate_keeps_the_record`、kit |
| Vassal | `vassal_plays_an_estate`、kit |
| Library | 何も落ちなかった。`library_may_set_aside_an_estate_only_in_the_buyer_s_turns` と変異 `library_reads_printed_types` を足した |
| `NoActionBuys` | 何も落ちなかった。`no_action_buys_refuses_an_estate_only_in_the_buyer_s_turns` と変異 `no_action_buys_reads_printed_types` を足した（Deluded の印をテストが立てる） |
| `DiscardAside` | 何も落ちなかった。`discarding_the_actions_set_aside_takes_an_estate_only_in_the_buyer_s_turns` と変異 `discard_aside_reads_printed_types` を足した（呼ぶ Famine は Hex で、まだ動かないので、テストがステップを積む） |
| Fear（`receive` の手札の確かめ、`DiscardOne::allows`） | 何も落ちなかった。`allows` には `fear_may_discard_an_estate_only_in_the_buyer_s_turns` と変異 `fear_reads_printed_types` を足した（Hex の受け取りはまだ動かず、`run_steps` で積めるステップでもないので、テストは決定の合法手の確かめを直接呼ぶ）。`receive` の確かめ（5枚以上の手札に Action か財宝があるか）はテストがない。フックを動かすにはカーネルの中の `Steps` と、まだ呼ばれない `receive` の振り分けが要る。後の作業の一覧に書いた |
| Locusts（`GainCheaper::allows`） | 何も落ちなかった。`locusts_may_gain_an_estate_only_in_the_buyer_s_turns` と変異 `locusts_reads_printed_types` を足した（廃棄した札が Village の時、Estate は買った人のターンにだけ Action を共有する。テストは決定の合法手の確かめを直接呼ぶ） |
| 財宝の答えと `safe_treasure`、Bandit、Mine（2か所） | 当てはまらない。財宝を読み、Estate が足されるのは Action と Command だけ |
| Bureaucrat（2か所） | 当てはまらない。勝利点を読み、Estate は印刷でも勝利点 |
| Attack の窓 | 当てはまらない。Attack を読み、Estate に Attack は足されない |
| Band of Misfits、Overlord | 当てはまらない。印刷では Action でなく、手番の種別では Command なので、どちらでも選べない |

- 形式モデルとターンの確かめ: `PlayInPlace.tla` の `PEst` は、Estate の使用が脇の札を `Aside("inh")` で置いたまま使う形で、`TypesNow` は手番のプレイヤーの購入で Estate に Action と Command を足す。どちらも今のコードと同じなので、読んで変えず、道具も動かさなかった。`verify-turn-sequence` の確かめは追加ターンの列を見るもので、Inheritance は触らない。読んで変えなかった。
- Python: 版 1 では `Game(...)` が王国の札の名前だけを受け取り、Inheritance のある対局は Python から作れなかった。版 2 の単位が `landscapes` と `mouse` の引数を足した。

## 符号化の版 2 の単位（m1-encoding-v2）

行が持たなかったもの（Debt、Way と脇の札、Event と各プレイヤーのトークンの下の札）を行に入れ、準備が受け入れる王国の全部を、学習側が遊べるようにした。符号化の設計と欄の表は [batch-and-python.md](batch-and-python.md) の「版 2（m1-encoding-v2）」にある。

### 決めたこと

- 観測に足した読み手は 2 つで、どちらも公開の状態をそのまま返し、`State` の欄は変えない: `Observation::debt(p)`（`Tokens::debt`）と `Observation::landscapes()`（`Landscapes::ids`）。`Observation::has_way` と `has_inheritance` は、`check_setup` の拒否にだけ使っていたので消した（`landscapes()` の一覧から分かる）。
- 欄は 5 つ（`debt`、`landscapes`、`mouse`、`inherited_bought`、`inherited_card`）で、区画に Possession の廃棄置き場を 2 つ足した（`Zone::PossessedTrash`。観測の読み手は前からあった）。行は 1,811 から 1,952 個になった。`VERSION` は 2 である。カーネルのファイル（`state.rs`、`turn.rs`、`frame.rs`、`setup.rs`、カードのファイル）は変えていない。
- `check_setup` は Way も Event も拒まない。拒否のテスト 2 つは、受け入れて行が持つことを確かめるテストに変えた。
- 合法手の欄は変えない。Way の選択は、ターンの構造が `step` 2 で尋ね、合法手は Stop と Way のカード番号の 2 つである。Event を買う答えは、Buy の決定の合法手にカード番号で並ぶ。どちらも新しいテストが行で確かめる。

### 速さ（`actor_row` の中央値）

`speed state 33 5000 40 20261219`。main（fd84c53）と枝を交互に 3 回。`encode` の中で、`landscapes` の欄を `Err` を返す形で書くと、`encode` が 1,174 から 1,270 ns に延びた（+8 パーセント。原因は調べていない。`Err` の分岐を `assert!` に変えると 1,181 ns に戻った）。落とせない前提は、エンジンの一覧の容量が 6 であること（`MAX_LANDSCAPES`）で、`Inline::push` が超えれば止まる。残る増加は、区画 2 つの分である。

### 後の作業

- 見る人のログ（`view.rs`）は版 2 の行に入れない。形が学習側の作りに依る。
- ターンの Action、Buy、コイン、Potion は観測に読み手がなく、行にない。Debt を返せるかは、コインが行にないので知れない。
- Way の選択が、どのカードのプレイについて尋ねているかは、行にない（フレームの欄）。
- 山札の位置（320）と行動空間（792）は変えていない。
