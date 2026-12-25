# エンジンの設計（M1）

M1 で作るエンジンの型と骨格の設計を記録する。型、関数の形、モジュールの割り当ては `engine/` にある。決定の要点は [ADR 0010](../adr/0010-engine-architecture.md) にある。

ルールブックは `sources/rulebooks/text/` の文字起こしを、その場で読んだ。ページは PDF のページ順（文字起こしの改ページで数えた番号）で書く。ルールは私たちの言葉で書き、文面は写さない。

この文書が書くエンジンの振る舞いは、断りがない限り動いている。各節の「確かめたこと」には、何を確かめるテストと検査があるかを書き、動かした結果として書くものにはコマンドを添える。`engine/src` に `todo!` は残っていない（`grep -rn 'todo!' engine/src` は何も出さない）。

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

// 探索: `next` に写す。`next = *node` と同じ値で、使っていないフレームを写さない。
next.clone_from(node);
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

**状態は1つの `Copy` の値である。** `State`（`engine/src/state.rs`）は、全部の区画を固定長の配列か固定容量の列で持つ。複製は `let b = a;` のメモリコピーで（同じ場所に何度も写す呼び出し側は、使っていないフレームを写さない `b.clone_from(&a)` を使う）、`Vec` や `Box` の欄を足すと derive が通らない（E0204）。大きさは 19,880 バイト、最大のフレームは 12 バイト（上限 `FRAME_MAX` は 12）（下の「サイズの測り方」）。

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

行動空間は `Choice::Card(CardId) | Mode(u8) | Stop` で、`Choice::index` は 0 から 791 である。モードが 0 から 7、Stop が 8、カード番号 `c` が `9 + c` になる（A1）。モードと Stop を先に置いたので、`ids.txt` にカードを足しても、どの番号も動かない。カードの数は 783 で、合計は 792 である。テストは最後のカード（番号 782）が 791 になることも確かめるので、番号の付け替えはそこでも落ちる。カード番号は `data/cards/ids.txt` の行で決まり、追記しかできない（F3）。決定の種類 `DecisionKind` は、尋ねたカードの番号と、そのカードの `frames!` の中の位置で、どちらも手で番号を振らない。モード 7 は Debt の返済（`Choice::PAY_DEBT`）、モード 6 は Coffers を使う手（`Choice::SPEND_COFFERS`）に取ってあり、どの決定でも同じ意味である（下の「Overlord と Debt の単位」「使うトークンと支払い」）。そのため、カードとフェイズの決定が使えるモードは 8 つのうち 6 つで、`modes!` の定数の検査が 7 つ目を拒む。モード 5 は、Action フェイズの決定では Villagers を使う手（`Choice::SPEND_VILLAGER`）で、6 つのモードを持つカード（Scrap）の決定ではカードの答えである。

## 統合の決定

土台は案 B である。統括の読みと、案を伏せた審査役の点（B 24、A 21）が一致した。理由は次のとおり。

- 状態は `Copy` でヒープがなく、未来（生成器、山札の順番）を持たない。大きさは案 B の 2,860 バイトに対し、案 A は 6,352 バイトだった。どちらも審査役が各案の骨格で測った、設計を決めた時の値である。今の `State` の大きさは下の「サイズの測り方」にある。
- 情報の型は、プレイヤーごとの種類の数と「見た」印で、サンプリングは見る側の知識を守る。
- 行動空間は全カード共通のカード番号で、番号の意味が王国によって変わらない。
- 止まった位置ごとに型があり、答えの型が止まった位置で決まる。フックは種別に照らして確かめる。

案 A から移したもの（G）と、土台の直し（F）。「実装した」は、動いていて、テストか検査が守っているという意味である。

- G1 効果の順番: 実装した。フックは状態を読むだけで、`Plan` に手順を足す。引く、捨てる、公開する、見る、獲得する、廃棄する、使う、脇に置く、尋ねる、と +アクション などの数の増減も手順である。数も手順にしたのは、後の拡張で数の増減に割り込むもの（-1 コインのトークン、Possession で所有者に回る Debt）があるからと、全部を手順にすると「書いた順が実行の順」に例外がなくなるからである。引く手順は途中のシャッフルで止まれる（`When::Shuffle` の窓）。持続の効果の登録だけは手順にしない。誰も割り込めず、フックが返るまで誰にも見えないからである。`#![deny(unused_must_use)]` を付けた。
- G2 場に残る理由: 実装した。場の記録ごとの `keeps`（その札が残る限り残る札の集合）と、保留効果の登録ごとの札（`Share`）。Throne Room と Royal Carriage は `Plan::play` などに自分を渡して、明示的に登録する（Band of Misfits は、Q-0020 の答え B により登録しない。下の「Band of Misfits の単位」）。スタックからは導かない。Vassal は自分を渡さないので残らない。（2025 年 2 月のエラッタのページによれば、現行の Band of Misfits は持続カードを使えず、持続カードの効果のホストにならない。ページから読んだことで、作っていない）
- G3 複数枚の選択: 実装した。呼び出し側には、1種類か Stop を1つずつ、非減少の順で出す。ループはエンジンが持ち、カードは `Selects` で集合を頼み、`Selection` を1回だけ受け取る。集合が届かなければならない枚数（実効の最小）は、`min` と `max` と、源にあって `allows` が認める札の数の、一番小さいものである。`max` に達していない間、ある種類を出すのは、その種類以上でまだ選んでいない認められた札（その種類を含む）で、`min` と認められた札の数の小さい方（`pick_legal` の `need`）に届く時だけである。Stop は、集合が `need` に達してから出す。`min` が `max` 以下なら `need` が実効の最小で、どの選び方でも集合は実効の最小より小さくは閉じず、大きさが実効の最小から `max` までの認められた札の集合には、どれもちょうど1つの選び方で届く（`frame.rs` の `pick_legal`。テスト `the_legal_lists_reach_each_set_of_allowed_size_once` が、ランダムな源、最小、最大、`allows` でこれを確かめる）。自己検査は、閉じた集合が実効の最小より小さければ失敗にする（`Steps::closed_set` が数え、`check_end` が報告する）。`min` が `max` を超える仕様をもつカードはない。そのときも `need` は `min` を読むので、Stop は出さず、集合は `max` で、`min` に届かずに閉じる。届くのは、どの選びも `need` 枚を手の届く所に残す、`max` 枚の集合だけである（Copper、Estate、Smithy 2 枚の手札、`min` 3、`max` 2 では、Smithy 2 枚の集合に届かない）。自己検査は、この閉じ方を最小に届かないものとして数える（動かすカードがないので失敗にならない）。`min` が 1 以上で源に認められた札がない時、合法手は空ではなく `[Stop]` になる。決定が呼び出し側に戻りうる（`auto_single` を無効にした時と、最初の決定を手が1つでも返す規則の時）。基本セットのカードはここに届かない（Militia は手札が3枚を超える時だけ、Poacher の `min` は手札の枚数で抑えられる）。テスト `no_admitted_card_leaves_only_stop` がこれを固定している。
- G4 呼び出し側の例: 実装した。`engine/examples/caller.rs`。
- G5 引きの抜けたログの再生: 観測の単位で実装した。札のない `Drew` と `Top` を `fallback_seed` の乱数で答える（「観測、サンプリング、ログ（観測の単位）」）。これだけではサイトのログを再生できない（後の作業の「再生」）。引きの抜けたログは、全部の選択を持つ記録から札だけを抜いたもので、一人のプレイヤーの視点のログではない（「ログと再生」の最初の項）。
- G6 誰の手番かによる種別: 実装した。`State::types_of(slot)`。Estate は、Inheritance を買ったプレイヤーのターンの間だけ、どこにあっても Action と Command を足される。Supply の山についての問い（準備の王国の確かめ）と対局の終わりの問いは印刷された種別（`info`）を読む（下の「Inheritance の単位」）。
- G7 1つしか手のない決定: 実装した。`Rules::auto_single`（既定で有効）。`Rules` は状態とログに入る。有効でも、決定を1つも返さなかったターンの次のターンでは、最初の決定を手が1つでも返す。1ターンに多くて1回で、`step` は2ターン以内に戻る（`docs/rules/turn-structure.md` の A1）。
- F1 Band of Misfits と Overlord: 実装した。`Me` に `host`（場に残る札）と `this`（「この札」が指すもの）を分けた。Band of Misfits は `Plan::play_supply`（Dominion-Rules-DarkAges の PDF 5 ページ目）。Overlord も単位 4 から `Plan::play_supply` を使う（Q-0007。手元の Empires のルールブックの「なる」形 `Plan::become_card` と `acts_as` は消した）。2025 年 2 月のエラッタのページは、現行の Band of Misfits と Overlord が選べるのを持続でないカードだけにする（Q-0007 に記録）。Band of Misfits の動かし方は下の「Band of Misfits の単位」にある。
- F2 Reckless: 実装した。`EngineFrame::Playing { me, follow }` で、1回の使用の中で指示を2回たどる。値は Trait のカード `Reckless` の `TraitRule` が持つ。場から捨てる時に山へ戻すのは `Move::ReturnFromPlay` である（下の「Trait の単位」）。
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

- 山札の位置の符号: 種類の上限 `MAX_KINDS` は 63 である。不明の印 `0xFF` は「種類 63 を両方が見た」の符号なので、63 番の種類がなければ、どの分かった位置もこの値にならない。全部の種類と全部の「見た」の値を回すテスト `deck_cell_never_reads_as_unknown` を足した。
- `Played::keeps`: 8 個の配列をやめ、場の記録の集合 `HostSet` にした。幅は `IN_PLAY_CAP` ビット（256）で、場の記録は 256 なので、何枚の Royal Carriage が同じ札を残しても溢れない。`HostSet` はバイトの配列で持ち、`Played` と `Listener` に揃えの詰め物を足さない。
- Sentry: 見ている札がある時だけ、運命を選べる（`FateOf::allows`、`State::looked`）。山札と捨て札を合わせて1枚しかなければ、決定は1つで終わる（Dominion2nd の PDF 8 ページ目、14 ページ目）。戻す2枚の順は、`place_known` で決める。順を変えない答えでも動かす手順を計画する（相手の印を消すため）。

型か書いたルールを変える決定。ページは各項の括弧に書いた。

- 窓の時点: Buy フェイズの始めの窓は、Action フェイズが終わった時、最初の財宝の決定の前に開く（`ActionPhase::resume`）。ターンの終わりの窓は、Clean-up で引いた後、このターンの保留効果が消える前に開く（Dominion-Nocturne-Rules の PDF 10 ページ目、11 ページ目）。
- 窓の源: 酒場マットの札は窓で使用済みの印を付けない。マットの枚数が上限になるので、2枚の Ratcatcher を同じ窓で呼べる（Dominion-Adventures-Rules の PDF 5 ページ目）。場に残すだけの保留効果（`hold_until_next_turn`）は窓に出ない。Outpost はこれを使い、次のターンの始めに何もしない。
- 保留効果の名前: `Source::Pending` は保留効果の表の番号で、決定では登録したカードの番号で表す。Boon が登録した保留効果（The River's Gift）も名前を持てる。
- Inheritance: Estate は脇の札の能力を得ない。使う時、窓の候補、Duration の判定は、どれも Estate 自身のフックを読む（`State::behavior`。前の `behavior_of` は消した）。Estate の `PLAY` が、使ったプレイヤーの脇の札を置いたまま使う。
- 見え方: 手札から山札の上は、いつも持ち主だけ。公開してから置く（Bureaucrat）のは別の動詞 `reveal_topdeck` にした。捨て札を探して札を取っても、一番上は残る（Q-0004、「捨て札から札が離れた時」）。何枚かを一度に捨てた時と Clean-up の一番上は、捨てた札の中から `Chance` で決める。プレイヤーの選択でも、種類の番号の最も大きい札でもない。仮定として Q-0004 と Q-0009 に書いた。ルールブック（Dominion2nd の PDF 5 ページ目、7 ページ目）は、どの札を上にするかをプレイヤーに任せている。偶然の一番上は、ルールブックが許す並べ方の1つだが、手札の札を場の札の下に隠す選択をプレイヤーから取り上げる。裁定に従い、この違いを報告した。
- 山札: 山札から札を取る動詞は全部、山札が足りない時、残りの位置の種類を先に固定し、シャッフルした札をその下に置く（Dominion2nd の PDF 8 ページ目、`zones.rs` の説明）。
- 追加ターン: プレイヤーと種類ごとの数をやめ、順番を持つ列（プレイヤー、種類、数）にした（`ExtraTurns`）。容量と、満杯の時の扱いは下の容量の表にある。別のターンに予約された Possession のターンは、Q-0011 のユーザーの答え（2026-12-17）に従い、直前のターンのプレイヤーの項目から取る（`ExtraTurns::take`）。
- 準備の上限: `stack_bound`、`pending_bound`、`pinned_bound` は、実際のフレームから導き、乱数の対局で深さと表の使用を測って決めた（容量の表）。
- 2つの裁定: Trait が指示を2回たどる時、Way は2回たどらない。Way は指示の代わりなので、2回目の対象がない（DomPlunder の PDF 8 ページ目）。何枚かを一度に廃棄する時は、全部を先に動かし、廃棄で起きることをその後に解決する（Dominion-Rules-DarkAges の PDF 3 ページ目、6 ページ目）。エンジンは、全部を動かした後、札ごとに1つの廃棄の窓を開く（`turn::open_each`）。どの札自身のトリガーから行うかは選べる（`Window::group`）。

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
| `look_top` | 山札の上（位置は動かさない。カードが終わるまで山札から離れた札として扱う） | 持ち主 |
| `reveal`、`reveal_hand` | 手札（動かさない） | 公開。`reveal` 1回が付ける印は、その種類に1枚まで |
| `reveal_top` | 山札の上から表向きの脇の群 | 公開 |
| `reveal_in_place` | 山札の上（動かさない） | 公開 |
| `top_to_hand` | 山札の上から手札 | 公開 |
| `shown_to_hand` | `reveal_in_place` で全員に見せた上の数枚のうち、種類で名指した1枚を手札へ。残りは位置も、知られていることも変わらない。見せていない札が混ざっていれば止まる | 公開 |
| `reveal_discard` | 捨て札全部（動かさない） | 公開 |
| `gain` | Supply から捨て札、手札、山札の上 | 公開 |
| `trash`、`trash_selected`、`trash_from_deck` | どこからでも廃棄置き場。`trash_selected` は山札全体（`Loc::Deck`）からは何もしない | 公開 |
| `discard`、`discard_from_deck` | 1枚を捨て札へ | 公開 |
| `discard_selected` | 何枚かを一度に捨て札へ。山札全体（`Loc::Deck`）からは何もしない | 枚数が公開。一番上は捨てた札から `Chance` |
| `discard_from_top` | 表にした山札の上の札のうち、選んだ位置の札を一度に捨て札へ。残りは順を保つ | 公開。一番上は捨てた札から `Chance` |
| `discard_aside`、`discard_aside_of` | 表向きの脇の群（またはその中の1つの種別）を一度に捨て札へ。種別は手順が `types_of` で種類の集合にして渡す | 公開。一番上は `Chance` |
| `shuffle_aside_into_deck` | 表向きの脇の群と山札を混ぜる | どの位置かは非公開 |
| `deck_to_discard` | 山札全部を捨て札へ | 非公開 |
| `topdeck` | 手札から山札の上 | 持ち主（いつも） |
| `reveal_topdeck` | 手札から山札の上、途中で見せる | 公開 |
| `discard_to_deck` | 捨て札を探して山札の上 | 持ち主 |
| `discard_to_deck_shown` | 名前を言った札を、言った枚数だけ一度に捨て札から山札の上。途中で一番上に来た札は見せない | 公開 |
| `set_aside` | 手札から表向きの脇の群 | 公開 |
| `aside_to_hand` | 表向きの脇の群から手札 | 公開 |
| 見た札を1枚、表向きに捨てる、廃棄する（`discard`、`trash` を `Loc::DeckTop` から） | 見た札は持ち主の手にあるので、相手に見えるのは出た札の種類だけで、どの位置から出たかは見えない | 相手の印は、出た種類のものが1つ消え、ほかは残る。残った札は印と種類の順に並べ直し、空いた位置を示さない（`Zones::take`） |
| `place_known` | 山札の上に戻す札のうち、次の位置に置く1枚を決める | 持ち主。戻す札の全部から、相手の印が消える（順を変えなかった時も） |
| 使う、呼ぶ、「この札」をマットや廃棄置き場へ | 場への出入り（入るのは `Zones::enter_play`、出るのは `LeavePlay`） | 公開 |
| シャッフル | 山札に残る位置を先に固定し（誰も見ていない分かった位置）、捨て札をその下の不明な位置へ | 非公開 |
| Clean-up | 手札と、場に残らない札を、一度に捨て札へ | 枚数が公開。一番上は捨てた札から `Chance`。場の札は公開、手札の残りは持ち主の移動。手札は全部動くので、相手が手札に付けていた印は捨て札に移る |
| Inheritance | Supply から長く脇に置く記録へ（Estate のトークンの下） | 公開 |
| `hand_to_island_mat` | 手札から Island マット | 公開 |
| `top_to_village` | 山札の上から Native Village マット | 持ち主 |
| `village_to_hand` | Native Village マット全部を手札 | 持ち主。枚数は公開。相手の印は札と一緒に動く |
| `set_aside_down` | 手札から、待つ効果の裏向きの群（`Loc::Waiting`） | 持ち主 |
| `return_to_hand` | その群から手札 | 持ち主。どの効果の札が戻ったかは公開なので、群が1枚だけか、群の全部が同じ種類で相手がその全部を見ているなら、その相手には戻った札が分かる。ほかの2枚以上なら、どれが戻ったかを知るのは、持ち主と、戻りを見る相手（持ち主のターンを操る人）である。戻りを見ない相手の印は、種類ごとに1つ下げる（`Zones::forget_waiting`） |
| `set_aside_top`、`set_aside_selected` | 山札の上の1枚（Archive）、選んだ手札（Gear）か場の札（Crypt）から、その使用の裏向きの群 | 持ち主。場の札から置く時は、どの札が場を離れたかが公開なので公開 |
| `return_group` | その群の全部を手札（Gear） | 持ち主。枚数は公開。相手の印は札と一緒に動く |
| `strand_group` | その群の全部を、戻す効果を失った札の区画 | 持ち主。枚数は公開 |
| `LookMat`、`LookWaiting` | Native Village マットと裏向きの群（動かさない） | 持ち主。Possession のターンの始めに、操る人に見せる（`turn::look_face_down`、Q-0062） |

見た印の決まり。

- 公開の移動では、両方が札を知る。見た印は札と一緒に動く（`hand_seen`、`discard_seen`、両方が見た山札の位置）。
- 見た印は、相手が証明できることの下限である。手札の札を見せる `reveal` は、その種類の印を1枚までしか付けない。同じ種類を2回見せても、相手には同じ札をもう一度見たのと区別できず、2枚目は証明できないからである。同じ種類を何枚か同時に見せる動詞が要る時は、枚数を持たせる（M1 のカードにはない）。
- 一括の移動（`discard_selected`、`trash_selected`）は、山札全体（`Loc::Deck`）からは何もしない。`Loc::Deck` からの移動は一番上の位置しか取れないので、数えた枚数と動く札が合わず、動かなかった種類が一番上に見えてしまう。山札の位置から選ぶ時は `Loc::DeckTop` を使い、M1 のカードに山札全体から選ぶものはない。
- 持ち主の移動では、持ち主が札を知る。Possession のターンは、ターンを操る人も知る。相手には、元からは見えない札が出て行き、先には不明な札が入る。
- 何枚かを一度に捨てる時と Clean-up では、枚数は公開で、捨てた札の中から `Chance` が選んだ1枚が一番上として公開になる。残りは持ち主の移動として扱う。ただし Clean-up は手札を全部動かすので、相手が手札に付けていた印はそのまま捨て札に移る。Dominion2nd の PDF 7 ページ目と 12 ページ目が、一番上以外は見せなくてよいとする。どれを上にするかはルールブックではプレイヤーに任されている（同 5 ページ目、7 ページ目）。決定にすると毎ターン1つ増えるので、統括の裁定で偶然にした。仮定で、Q-0004 と Q-0009 に結びつけた。
- 見た印のある区画から、相手の見ていない札が出て行く時は、印のある全部の種類の数を1つずつ下げる（0 で止まる）。出て行った札が、どの種類でもありえたからである。本当の種類だけを下げると、相手は「どの札が出たか」で違う2つの状態を見分けられてしまう。
- シャッフルは捨て札を山札の不明な位置にし、捨て札の見た印と一番上を消す。
- 捨て札から札が離れた時、一番上は、その札が離れたのでなければ残る。詳しくは下の「捨て札から札が離れた時」に書く。
- 山札から札を取る動詞は全部、山札が足りない時、残りの位置の種類を先に `Chance` で固定し（誰も見ていない分かった位置になる）、シャッフルした捨て札をその下の不明な位置にしてから動く（Dominion2nd の PDF 8 ページ目）。固定とシャッフルは `Move::Shuffle` が行い、動詞は自分ではシャッフルしない。手順が、足りない時に先に `Shuffle` を行い、シャッフルの窓を開く。不明な位置の札は1つの `pool` から決まるので、先に固定しないと、古い札と新しい札が混ざり、1枚の山札を見る Sentry がシャッフルした札を見てしまう。
- 札が元の場所を離れた後の移動は何もせず、`Outcome::moved` を 0 にする。`Counts` は引く前に確かめるので、下に溢れることはない。
- Possession のターンに、所有された人の札を廃棄する動詞は、札を廃棄置き場でなく `Loc::PossessedTrash` に置く（Dominion-Alchemy-Rules の PDF 5 ページ目）。`Zones::apply` は、`controller` が `owner` と違う時をこのターンとして読む。
- Library の引きは、引いた札を `after` の続きに渡す。山札を空にしてシャッフルしても、表向きの脇の群は混ぜない（Dominion2nd の PDF 13 ページ目）。
- 山札の分かった位置は、山札のどこにあってもよい。Bureaucrat の連続や、後の拡張の途中に置く札もこの列で表せる。

### 捨て札から札が離れた時

捨て札の途中から札を取っても、一番上は取る前と同じ札である（Q-0004、ユーザーの回答）。エンジンは捨て札の順番を持たない（Dominion2nd の PDF 9 ページ目が、保たなくてよいとする）ので、種類 K の札が離れた時の一番上を次のように決める（`Own::lost_top`、`Zones::uncover`）。

| 離れる前の一番上 | 離れた後の一番上 |
|---|---|
| K でない | 残る |
| K で、ほかに K が残る | K のまま。どちらの K を取ったかは取る人が決めることで、誰にも何も知らせない |
| K で、最後の1枚 | 残りから `Chance` で決めて公開する。残りがなければ、一番上はない |
| 効果が一番上の札そのものを指す（`Loc::DiscardTop`） | 同じ種類が残っていても、残りから `Chance` で決めて公開する |

何枚かが一度に離れる時は、全部が離れた後の捨て札で同じ決まりを1回使う。途中で一番上になった札は、誰にも見えず、印も付かない。

捨て札から札を取る動きは次のとおりである。

| 動き | 使うカード | 一番上の扱い |
|---|---|---|
| `DiscardToDeck` | Harbinger、The Moon's Gift | 種類を選ぶ。持ち主だけが見る |
| `DiscardToDeckShown` | Bad Omens（Copper を2枚まで一度に） | 種類を選ぶ。公開 |
| `enter_play` で `Loc::DiscardTop` から | Vassal（今捨てた札を使う） | 一番上の札そのもの。公開 |
| `enter_play` で `Loc::Discard` から | Courier（山から1枚を使う） | 種類を選ぶ。公開 |
| `Trash`、`Discard` で `Loc::Discard` から | 今はない | 種類を選ぶ。公開 |
| `TrashMany` で `Loc::Discard` から | 今はない | 種類を選ぶ。全部を一度に。公開 |
| `Shuffle` | 山札が足りない時 | 全部が離れるので、一番上はなくなる |

相手に見えるのは、一番上が変わったかどうかと、枚数である。持ち主だけが見る動き（`DiscardToDeck`）で相手が知ることを、相手から見て同じ2つの世界で確かめた。どの場合も、一番上は E で、G がその下にある。

| 世界 1 | 世界 2 | 相手から見て | 相手の記録 |
|---|---|---|---|
| E は1枚。G を取る | E は2枚。E を取る | 同じ。どちらも E が一番上に残り、1枚減る | 山札の上は不明のまま。離れた札はどの種類でもありえるので、捨て札の印は種類ごとに1つ下がる。見えている E の印は1つ残る |
| E は2枚。G を取る | E は2枚。E を取る | 同じ | 同じ |
| E は1枚。E を取る | E は1枚。G を取る | 違う。世界 1 では一番上が E でなくなる | 世界 1 では、離れた札は E だと分かる。山札の上の E に、両方が見た印が付く。捨て札の印は E の分だけが下がり、ほかの種類の印は残る。新しい一番上に印が付く |
| E は1枚。E を取る | E は2枚。E を取る | 違う。上の行と同じ理由 | 世界 1 は上の行、世界 2 は1行目 |
| 捨て札は E の1枚だけ。E を取る | 世界 1 と同じ札しか取れない | 捨て札がなくなる | 山札の上は E だと分かる |

つまり、隠して動かした札の種類が相手に分かるのは、一番上がなくなった時だけで、それは卓でも同じように見える。一番上が残った時に相手が知るのは、離れた札が一番上の種類の最後の1枚ではなかったことだけである。記録は、知っていることの下限であり、次の2つは持たない。一番上がなくなった時に、その種類が捨て札にもう残っていないこと（観測は「ない」を持たない）と、捨て札の中身を全部知っている相手が、残った一番上と枚数から引き算で分かること（手札の印と同じで、離れた札の候補が1つに絞れても印にしない）である。

- ログ（`view.rs`）: 一番上がなくなった `DiscardToDeck` は、相手のログにも札の名前を書く。残った時は枚数だけである。
- 二つの世界の検査（`obscheck.rs`）: 一番上の種類が変わったことを区画から読み、山札に載った札をその位置で読む（`TOP_TO_DECK`）。この読みがないと、山札の上の印を説明する行いがなく、正しい組が落ちる。一番上が変わらない時は、枚数だけを読む（`LEFT_PILE`）。比べることは減らしていない。捨て札の最後の1枚を取る動きは、シャッフルとは読まない。
- 自己検査の独立の記録には、捨て札から山札に置く動きを読むものがない。一番上が捨て札にある札であることは、区画の不変条件が毎手確かめる。
- 確かめるテスト: `row_discard_to_deck`、`the_last_of_the_top_s_kind_is_known_where_it_went`、`cards_that_leave_the_discard_pile_together_leave_one_top`（`zones.rs`）、`harbinger_takes_a_card_from_under_the_top_and_the_top_stays`、`the_other_player_cannot_tell_the_top_s_twin_from_another_card`、`the_other_player_sees_the_last_of_the_top_s_kind_go_onto_the_deck`（`harbinger.rs`）、`vassal_plays_the_card_on_top_and_not_its_twin_under_it`、`the_log_names_a_card_put_on_the_deck_when_the_top_of_the_pile_went`（`view.rs`）、`the_top_that_went_onto_the_deck_is_read_where_it_lies`（`obscheck.rs`）。

## マット、待つ効果の脇の札、「この札」

後の拡張も使う4つの形である。

1. **プレイヤーごとのマット。** `Own` の `Counts` 1つと、`Loc` の値1つで持つ。
   - 公開のマットは札の数だけを持つ（酒場、Island。後の Exile も同じ）。63 バイト × 2人。
   - 持ち主だけが見るマットは、相手が知っている札の印（`village_seen`）を手札の `hand_seen` と同じ決まりで持つ（Native Village）。126 バイト × 2人。
2. **待つ効果が脇に置いた札。** `Zones::waiting` の1つの列に、両プレイヤーの札を並べる。1枚は 2 バイトで、群（`Group`: 持ち主と、効果の番号）と、札と誰が見たか（山札の位置と同じ `Cell`）を持つ。どの効果が待っているかは公開なので、群も公開である。表向きに置く札は「両方が見た」札になる。
   - 列はいつも値の順に並べる。同じ札の集まりが、置いた順によらず同じ値になる。観測は、相手の見ていない札を隠してから並べ直す。
   - 次のターンのフレームは大きさ 0 のままで、札を持たない。Haven の札は全部で1つの群に入り、保留効果は数を持つ1項目にまとまる。解決のたびに、群のどの札を手札に戻すかを持ち主が選ぶ。別々の Haven の順を選べる決まりと同じ結果になる。
   - 1回の使用の札をまとめて扱う効果（下の表）は、空いている番号の群を使用ごとに1つ取り（`State::free_group`）、`Plan::keep_group` で残す。効果は `Pending::groups` の1項目（`GroupEffect`、5 バイト: 群、札の種類、場の記録、このターンに済んだか）で、群に札がある間、持ち主のターンの始めごとに札の `GROUP` フックを1回呼ぶ。群が空になった時に項目が消え、札はそのターンの Clean-up で場を離れる。何ターン続くかはどこにも書かない。フックが全部を戻せば次のターンで終わり（Gear）、1枚ずつ戻せば札の数だけ続く（Archive、Crypt）。
   - この項目を `Listener` にしないのは、まとまらないからである。項目は使用ごとに別で、`Listener` は1項目 52 バイト（うち 32 は場の記録の集合）なので、下の最も悪い王国の 120 項目で 6,240 バイトになる。`GroupEffect` なら 600 バイトである。
   - 2つの群が同じターンの始めに戻る時は、持ち主が順を選ぶ（turn-structure.md の W1）。窓の答えは札の名前なので、同じ札の群がほかにも待っていれば、続けてどの群からかを尋ねる（`WhichFirst`、決定の種類は Start/3）。群を1つずつ「これから」か「別の群」で尋ね、最後の1つは尋ねない。窓に待つのが同じ札の群だけの時は尋ねない。間に入るものがなく、どの順でも同じ状態で終わり、途中で誰も新しいことを知らないからである。
   - ターンの終わりに、群を残した札が場になければ、群は戻す効果を失った札の区画に移る（2025 年 2 月の Duration の規則）。準備が受け入れる札に、そうする札はまだない。
3. **「この札」が、使用が置いた所にまだあれば動かす。** `Step::MoveThis { me, to }` の1つにした。`This::InPlay` の時に `me.host` の記録だけを動かし、離れた札、Supply の札、脇の札では何もせず、`moved: 0` を返す。続きはその数で、動いたかどうかを知る。先は酒場マット、Island マット、Horse の山（`Loc::Supply`）、廃棄置き場（廃棄の窓を開く）である。
4. **戻す効果を失った脇の札。** 場にない Throne Room の2回目のように次のターンの効果が失われても、脇に置く指示は実行される（Q-0066）。この札は、プレイヤーごとに1つの区画 `Own::stranded`（相手が知っている分は `stranded_seen`、`Loc::Stranded`）に置く。戻す効果がないので、どの使用の札かは区別しない。脇に札を置く後のカード（Gear、Church、Crypt、Research、Archive、Cargo Ship など）も、戻す効果を失った札は全部この区画に入れる。持ち主が見られ（Possession の操る人も見る）、対局の終わりまで残って点に数える。費用は `State` が 252 バイト増えることと、`step` の命令数が多くて 2.7% 増え、`observe` が約 5% 遅くなることである（この区画のある頭とない頭を、共有の機械で比べた目安の値）。

| 形 | 使う後のカード |
|---|---|
| 公開のマット | Exile マット |
| 待つ効果の群（使用ごとに番号） | Archive、Cargo Ship、Church、Crypt、Research、Gear、Ghost、Save |
| 「この札」 | 自分を廃棄する、マットに置く、山に戻す札 |
| 戻す効果を失った札 | Gear、Church、Crypt、Research、Archive、Cargo Ship |

Archive、Gear、Crypt がこの形で動く。後のカードが足すのは次のものである。

- 表向きに置く形、獲得した札を群へ置く移動、群の札を使うこと。
- ターンの始めのほかで戻す効果と、今の形に入らないカード（[kernel-extensions.md](kernel-extensions.md) の「Z 脇の札と追放」）。
- 上限（`Kingdom::groups_bound`、`Kingdom::waiting_bound`）の表に、1回の使用が置く枚数の行を足すこと。

観測が失う知識が1つある。群の札を見ていて、戻りは見ない相手は、戻った1枚がその群のどれかだと知っているが、観測は「どれか」を持てないので、印を下げて忘れる。

この4つの形は `State` の 1,404 バイトを占める（欄の大きさからの計算）。Island マットが 126、Native Village マットと戻す効果を失った札が相手の知る分を含めて 252 ずつ、待つ札の列が 387 枚で 774 である。使用ごとの群の効果の表は、これと別に `Pending` の 722 バイトを使う。

**符号化の版 8 にない欄。** `encode::check_setup` は、Island、Haven、Archive、Gear、Crypt、Native Village のある対局と、Way の脇の札が Native Village の対局を、カードの名前で拒む。次の版に要るのは次の欄である。

- 両プレイヤーの Island マットの札の数（公開）。
- 両プレイヤーの Native Village マットの枚数。見る人のマット（操る人には操られる人のマットも）の中身と、相手のマットのうち見る人が知っている札。
- 待つ効果の群ごと（持ち主と効果の番号）の枚数と、群を残した札、このターンに済んだか。見る人が持ち主なら中身、相手なら見る人が知っている札。
- 両プレイヤーの戻す効果を失った札の枚数と、同じく中身か知っている札。

Treasure Map は行の区画の間で札を動かすだけなので、版 8 で通る。

Watchtower、Tunnel、Den of Sin、Trappers' Lodge のある対局も `check_setup` が拒む。窓が尋ねている札（どの札か）と、その札がまだ動いた先にあるかの欄が、行にないからである。

## 動いた札自身のトリガー、手札を離れる Reaction、場を離れた Action の後

窓（`turn::Window`）の3つの形である。どれも窓のソースを1つ増やすか、ソースの決まりを1つ変えるだけで、カードごとの場合分けはない。`State` もフレームも大きくならない（`FRAME_MAX` 12 バイト）。

1. **動いた札自身のトリガー（`Live::Moved`、`Source::Moved`）。** 獲得、廃棄、捨ての窓は、動いた札（`About::Moved(Moved)`）の種類が持つ `Live::Moved` のトリガーを、ほかのソースと並べて出す。働く相手は窓のプレイヤーで、獲得した人、廃棄した人、捨てた人である。
   - 種類だけで見つけ、獲得と廃棄の窓では札がどこにあるかを見ない。もう一度動いた後でも働く。捨ての窓では、札が捨て札にある間だけ働く。札を動かす指示は、下の「動いた札の行き先」の動詞で書く。
   - `Moved::own` が、まだ働いていないことを持つ。1回の移動に1回だけである。`Plan::gain_plain` は、獲得した札自身のトリガーが働かない獲得である（Port の2枚目）。
   - 何枚かを一度に廃棄すると、札ごとの窓が積まれる。`Moved::more` が、すぐ下の窓も同じ移動のものだと示す。上の窓に何かが待つ間は、下の窓の札自身のトリガーも並べる（`Window::group`）。選ぶと、その窓が上に来てから働く（`turn::take_own`）。自身のトリガーを持つ札の窓を上に積むので、そのトリガーが引いた Reaction は、ほかの札の廃棄にも使える。
2. **手札を離れる Reaction（`Live::HandDiscard`）。** 選ぶと、エンジンが先に手札から捨て、それからフックの手順を行う。使用済みの印を付けず、手札の枚数だけ選べる。窓の途中で引いた札も選べる。酒場マットの札と同じ決まりで、`Live::leaves` が2つをまとめる。手札に残る Reaction（Moat）は、今までどおり種類ごとに1回である。`Window::used` に載るものは増えない。
3. **場を離れた Action の後（`When::ActionResolved`）。** 窓は、Action の使用が終わると、札が場になくても開く。`Fired::play` は種類と、場にあるか（`PlayId::in_play`）を渡す。場を離れた札の種類は、窓のすぐ下の `NextPlay` から読む。まだ場にある札だけに働く Royal Carriage は、その条件を自分の `Behavior::WANTS` に書く。`WANTS` は、区画にある札のトリガーが、その出来事を望むかを答える。置いたまま使う札の使用は、窓を開かない（Q-0140）。

### 見ている札は山札から離れて置く

山札の上の札を見る、または表にするカードの途中でほかの効果が働く時、見ている札には届かない（turn-structure.md の W10、Q-0141）。カードごとでなく、手順の側の1つの仕組みで行う。

- `Plan::look_top` か `Plan::reveal_in_place` を書いたフックは、書いた全部のフレームの下に `EngineFrame::Looked { player, n }` を積む。`n` は、見た札のうち、まだ山札の上にある枚数である。見る手順が入れ、その札を動かす手順が減らし、カードが終わるとフレームが消えて 0 になる。札を戻して終わるカードは、閉じる手順を書かない。札を戻した後に、同じ文の中で引く、公開する、または山札の上に獲得するカードは、その前に `Plan::put_back` を書く（今は Catacombs と Ironmonger）。見た札の一部を戻し、残りを捨てるカードも、捨てる前に書く（Wandering Minstrel）。捨てた札の窓で山札の上に置かれた札が、戻した札の上に来るからである。書き忘れると、後の手順は戻した札を飛ばしてその下に働き、翻訳も準備も検査もそれを知らせない。`State` もフレームも大きくならない。
- 山札に触れる移動は、どれも `turn::apply` を通る。`apart` が、積みの中の `Looked` から離れて置く枚数を数え、`Zones::beneath` がその札を外して移動を行い、上に戻す。引く、見る、めくる、マットに置く、山札に置く、シャッフルする移動が全部同じ所を通る。シャッフルが要るかも、下の枚数で決める（`shuffle_first`）。
- 上から何枚目かで札を名指す移動（`Move::names_the_top`）は、解決しているカード自身が見ている札を動かす。ほかのカードがカードの途中で働くのは窓からだけなので、一番近い窓より上のフレームが、解決しているカードのものである（`own_look`）。
- 見ている途中に、同じ山札をもう一度見るカードは、作っていない。下の札を見ることはできるが、カードが読む位置（`State::known_top`、`Loc::DeckTop`）が外のカードの札を含むからである。`Step::Look` が止まって知らせる。

エンジンが動かす、山札の札を見るか表にするカードの全部。

| カード | 札を持つ場所 | 間に働きうるもの | 決まりに従うか |
|---|---|---|---|
| Sentry | 山札の上（`Looked`） | 廃棄で働く札、Tomb、Market Square、捨てた Tunnel、それらが獲得した札の窓 | 従う |
| Sentinel | 同じ | Sentry と同じ | 従う |
| Hunter | 同じ | 捨てた Tunnel と、それが獲得した Gold の窓。取った札が手札に移り、残りが一度に捨てられた後で開く | 従う |
| Lookout | 同じ | 同じ | 従う |
| Catacombs | 同じ | 捨てた Tunnel と、それが獲得した Gold の窓。3枚が一度に捨てられた後、引く前に開く | 従う |
| Sea Chart、Will-o'-Wisp | 同じ | なし。引いた後にめくり、すぐ動く | 従う |
| The Sun's Gift | 同じ | 捨てた Tunnel と、それが獲得した Gold の窓 | 従う |
| Bandit | 脇（表向き） | 廃棄で働くもの（Tomb、Market Square）、捨てた Tunnel と、それが獲得した Gold の窓 | 従う。山札から離れている |
| Sage | 脇（表向き） | 捨てた Tunnel と、それが獲得した Gold の窓 | 従う |
| Ironmonger | 山札の上（`Looked`） | 捨てた Tunnel と、それが獲得した Gold の窓。見た札はもう山札の上にない。戻した時は、引く前に閉じる（`put_back`） | 従う |
| Vagrant、Wandering Minstrel | 同じ | Wandering Minstrel が捨てた Tunnel と、それが獲得した Gold の窓。Action を決めた順に戻し、閉じた（`put_back`）後で開く | 従う |
| War | 脇（表向き） | 廃棄で働く札（コスト 3 か 4 の Rats など）、Tomb、Market Square、捨てた Tunnel と、それが獲得した Gold の窓 | 従う。山札から離れている |
| Famine | 脇（表向き） | なし。捨てるのは Action だけで、捨てた時に働く Action は今のカードにない | 従う |
| Library | 引いた札は手札、飛ばした札は脇 | なし。シャッフルで働くものは、今のカードにない | 従う |

Vassal は、捨てた後の捨て札の札を使うので、見ている札を持たない。Harbinger が見るのは捨て札である。Artisan が置くのは手札の札である。Bad Omens は山札を見ずに捨て札にする。Locusts は一番上の札を見ずに廃棄する。Hunting Lodge と Fortune Hunter は、準備が受け入れない。

後の単位への影響。

- 獲得した人でないプレイヤーの獲得の窓: 影響しない。別の `Window` を積めばよく、`Moved::own` を false にする。
- ターンを越えて続く効果、手番の外で使う札: 影響しない。手札から自分を使う Reaction（Sheepdog など）は、`Live` に「選ぶと使う」を1つ足し、`leaves` に入れる。
- Fortress（廃棄から手札に戻る）: 自分を動かすトリガーで、`take_moved(TakeTo::Hand)` で書く。
- 交換: 交換は獲得でないので、窓も自身のトリガーも開かない。
- Duplicate: 手番の外で呼んだ札を、そのターンの Clean-up で捨てる仕組みがない（`cleanup_discard` は手番のプレイヤーの場だけを片付ける）。それができるまで加えない。

**符号化。** 9枚とも版 8 の行で通る（テスト `a_row_gives_back_the_games_of_the_cards_with_a_trigger_of_their_own`）。新しい問いは、どれも行にある欄（尋ねるカードと何番目か、手札、酒場マット、山札の見た位置、Supply、合法手）で答えられる。行にないものは2つある。フェイズの窓の問いがどの出来事についてか（廃棄か、獲得か、Attack か、Action の後か）と、同じ移動の窓が後にいくつ待つかである。前は合法手の札が示す。後は、Market Square を今捨てても次の窓で捨てても得るものが同じなので、拒む理由にしなかった。

**自己検査のプール 44**（`TRIGGER_POOL`）: プール 42 と9枚。それより小さい番号のプールの対局は変わらない。独立の記録（`TriggerRecord`、`selfcheck/triggers.rs`）は、公開のログの廃棄と獲得から、札自身のトリガーが誰のために何回働くはずかを数え、エンジンが働かせた数（`Measure::own_fired`）と、窓が残っていない決定のたびに比べる。Market Square と Beggar の答えには、その札を捨てたことと、得る札の数を比べる。手札にもう1枚あった時は、同じ窓がすぐにそれを出すことも確かめる。見ている札の中から廃棄した Rats が引いた後は、次に山札から捨てる札か、山札の上に残る札が、見ていた残りの札であることを確かめる。Lost City の獲得の後は、相手の引きがすぐ次に来ることを確かめる。Haggler、Hoard、Collection の効果が作られたターンでは、獲得した人がそれを先に選べるので（W1）、窓が全部閉じるまでに来ることを確かめる。どの札が自身のトリガーを持つかは、カードの宣言を読まず、記録の側に書いてある。

**費用。** `speed play 40 3000 1 5` の1回の命令数（`/usr/bin/time -l`、共有の機械）は、この3つの形のない頭で 572.9 億、ある頭で 584.7 億で、2.1% 増える。対局と決定の数は同じである。

**拒む王国。** プール 42 の王国 20,000 の山の1つを9枚のそれぞれに替えても、準備が拒む王国はない。`stack_bound` の最大は 293 である（テスト `trigger_bounds_and_the_kingdoms_setup_refuses`）。

## 動いた札の行き先

獲得、廃棄、捨ての窓の効果が、その窓の札をさらに動かすための仕組みである。規則は turn-structure.md の W11。

- **場所の印。** `Moved::by` の1バイトが、窓のプレイヤー、購入かどうか、相手が札を見たか、移動が札を置いた所（`Spot`: 捨て札、手札、山札の上、廃棄置き場、操られた人の廃棄の脇）を持つ。札がそこを離れると窓の印を消し、後から同じ種類の札がそこに来ても戻らない。捨て札のシャッフルでも消える。印を消すのは `moving` で、ループの移動は `Step::Play` と、酒場マットから呼ぶ札が場に入る移動も含めて、全部その中で行う。
- **効果が自分で動かした札。** 窓を開く1枚の移動の `Outcome` も同じ印を持ち、窓の下で待つ `Deliver` の中で同じ所が消す。獲得した札をさらに動かす続き（Replace）は、その種類の札が捨て札にあるかではなく、`Outcome::lies` を読む。獲得した札の種別やコストを読むだけの続きは、札が離れた後でも同じに読む。
- **札が動く順。** カードの文が何枚かを捨てる時は、1つの手順で一度に捨てる（`discard_shown`、`discard_from_top`、`discard_aside`、`discard_selected`）。文がその前に別の札を動かす時は、それを先に計画する。窓は手順の間に開くので、1枚ずつ捨てると、まだ捨てていない札が残った所で Tunnel が尋ね、順を入れ替えると、手札に入るはずの Watchtower がまだない所で尋ねる。
- **大きさ。** この仕組みで `State` は増えない（`print_sizes`）。
- **手順と動詞。** `Step::TakeMoved`（`take_moved`: 山札の上、手札、廃棄置き場、待つ効果の群へ。廃棄は廃棄の窓を開く）、`PlayMoved`（`play_moved`）、`RevealMoved`（`reveal_moved`）、`GainFromTrash`（`gain_from_trash`）。札が動かせるかは `Fired::lies` が前もって答える。札自身の獲得先は `Behavior::GAINED_TO`（Den of Sin の手札）。`play_moved`、`gain_from_trash`、`take_moved` の手札と群への行き先は、まだ使うカードがなく、テストの中だけの振る舞いが確かめる。
- **上限。** `Kingdom::moved_bound` が、Watchtower が窓の中で廃棄して次の廃棄と獲得の窓が開く段と、一度に捨てた札の窓が待つ段を、積みの上限に足す。廃棄で札を得る種類は1段ずつで、Market Square は1枚につき1段で足りる。働いた後の段は Gold の獲得と廃棄だけで、それを聞いて札を引くか捨てる札がなく、使った Market Square が窓の中で手札に戻ることはないからである（テスト `nothing_that_hears_a_gold_draws_or_discards` が、聞く札が増えると落ちる）。Sewers がある時は、段に Sewers の問いと廃棄の窓を足し、廃棄で札を得る札は1枚ごとに1段と、何も得ない最後の1段を数える。Sewers が手札から廃棄した Rats の引きは、使った Market Square を手札に戻せるので、Rats の1枚ごとにも1段を数える（テスト `market_squares_redrawn_through_sewers_and_rats_stay_within_the_stack_bound`）。Watchtower と Cursed Village がある時は、Hex（Locusts と War）が段を最初から起こし直す分を足す。Hex は解決中はどちらの山にもないので、入れ子は `TRASHING_HEXES`（2）までである。その段の間の獲得の能力（Border Village、Farmland、Souk）の深さ（`gain_bound_again`）は、Sewers の輪と、Cheap で重なる Souk の枚数を入れない（どちらも `gain_bound` が1度数える）。Watchtower がない王国には、この段を足さない。そこで Locusts が Cursed Village を得て Hex が入れ子になる分は、`gain_bound` も数えていない（大きな余りのある上限に任せていて、証明はない）。王国 20,000 の最大は、積み、待つ効果の群、1種の `each` の順に、プール 58 で (280, 16, 3)、プール 63 で (272, 12, 3)、プール 64 で (339, 16, 3)、プール 75 で (276, 18, 5)、プール 0 で (371, 14, 3) で（テスト `the_bounds_of_the_listeners_that_act_each_time`）、`STACK_CAP` は 800 である。無作為に引いた王国で拒むものはない。探して作った Watchtower と Sewers の王国には、`STACK_CAP` を超えて準備が拒むものがある（[kernel-extensions.md](kernel-extensions.md)）。
- **速さ。** この仕組みのない main（5ce6fb1）と比べた命令数（`/usr/bin/time -l`、新しい札のない対局）は、`speed play` のプール 26 で +0.58%、プール 46 で +0.64%、プール 58 で +0.71%、`speed state` のプール 58 で +0.09% である。
- **自己検査。** プール 64（`MOVED_POOL`）はプール 58 と Groom、Watchtower、Den of Sin、Tunnel である。独立の記録（`MovedRecord`、`selfcheck/moved.rs`）は、公開のログと答えから、答え1つが札を1度だけ動かすこと、答えなしに札が動かないことを確かめる。Watchtower を手札に持つ人の獲得は、必ずその直後に Watchtower を尋ね、答えが動かした札については尋ねない。捨てた Tunnel は1度だけ尋ね、シャッフルで山札に入った Tunnel は尋ねない。捨て札に獲得し、シャッフルで山札に入った札についても、Watchtower を尋ねない。
- **獲得した札を使う札の組。** Tracker、Way of the Seal、Travelling Fair、Tiara は「このターンの獲得した札を山札の上に置いてよい」を1つの宣言（`may_deck!`、`cards/menagerie/way_of_the_seal.rs`）で持ち、`each_time` で立てる。札がまだ獲得した所にある時だけ尋ね、立った数だけ尋ねる（Q-0540）。Ghost Town と Night Watchman は手札に獲得する。プール 75（`MOVED_B_POOL`）は Intrigue のプール 52 にこの6種と Watchtower、Den of Sin、Tunnel、Haggler、Highway、Hoard を足す。記録（`MovedBRecord`、`selfcheck/moved_b.rs`）は、立っている効果の数を公開のログと Way の選択から数え、獲得した札がそれより多く尋ねられないこと、捨て札にある間は少なくもないことを確かめる。獲得した札が手札に入る種類は、自己検査が `GAINED_TO_HAND` に1か所で持つ。`Beside` は、Boon や Hex や廃棄された札の能力が獲得したその札を手札に数え、4種の「置く」を Watchtower の答えと同じに原因として読む。
- **窓の中の出来事を数えない記録。** 獲得と廃棄は窓を開き、その窓の中で、別の効果が同じ札をまた動かすか（Watchtower）、別の札を廃棄する（Sewers）。それぞれがまた窓を開く。そこで `Beside`（`selfcheck/beside.rs`）が、公開のログの1手ごとに、その原因を1か所で決める（`Beside::causes`）。原因は、その札を答えた問いの札か、開いている能力（廃棄された札の能力、Boon、Hex、Watchtower の答え、獲得した Port や城の能力）で、どれでもなければ使用中の札の指示である。War が廃棄するのは、直前に山札からめくった札だけである。答えが選んだ札をほかの人が得ること、Hunting Grounds と Sprawling Castle が選んだ土地を山にあるのに枚数どおり得ないこと、相手のターンに獲得した Haunted Castle が Gold を得ることは、ここで失敗にする。原因のない獲得を能力に付けるのは、尋ねずに獲得する能力だけにする。手札、コイン、Silver、Gold、Curse を数える記録（`WayRecord`、`OwedRecord`、`AdventureRecord`、`MenagerieRecord`、`MatRecord`、`Tallies`、`TriggerRecord`）は、獲得した札がその場所に残ると仮定せず、ここに尋ねる。Boon と Hex の動きと、Market Square、Tunnel、Skulk の Gold はログから外し、ほかはログに残す。`Beside::under` は、その時にまだ解決中の Hex で、山札を混ぜ直した時に `HexRecord` が除く。購入と Event の獲得を数える記録（`ListenerRecord`、`EmpiresRecord`、`ProsperityRecord`）は、外した後のログを読むので、組み合わせごとの許しを持たない。
- **動いた札がまた動く王国のプール。** プール 69（`MOVED_AGAIN_POOL`）は、大きさの上限で拒まれる組を除くどの王国にも Watchtower と Sewers を入れ、獲得や廃棄で働く札と、それを数える記録の札から残りを引く。無作為に引いた王国 20,000 のうち両方がそろう数は、プール 69 で 19,995、プール 0 で 142、プール 58 から 66 で 0 である。`cargo test` では `selfcheck_runs_clean_where_a_moved_card_moves_again` が回す。
- **窓を待つ記録。** 窓の中の決定が終わってから数える記録は、数える効果が開いた窓だけを待つ（`selfcheck.rs` の `outer_windows` と `asks_above`）。効果の下で前から開いている窓は待たない。たとえば、購入した札を Watchtower が廃棄すると、その札の獲得の窓は、廃棄の窓の下で開いたままになり、廃棄の窓は2枚目の Market Square を出さなければならない。2枚目の Market Square を確かめる記録は、答えた時より高い積みがある間だけ待つ。手札の最後の1枚を内側の出来事に使った時は、外の出来事には求めない。
- **記録の限界。** Market Square と Beggar の答えの記録は、得る札が足りない時も多すぎる時も落ちる。ただし、窓の下でカードの続き（Swindler や Upgrade の獲得など）か、別の獲得の手順か、残りの使用か、Hoard か Skulk の Gold が待っている時は、多すぎる1枚を見逃す。
- **二つの世界の検査。** 相手が待つ Tunnel の窓の数を知りうるかは、エンジンの印（`By::is_unseen`）ではなく、捨て札の山から読む（`obscheck.rs` の `visible`）。その種類の札のうち、見ていない1枚が山にある間は、待つ窓があると知りえない。違う枚数の Tunnel を同じ一番上の札の下に捨てた2つの世界は、ほかの検査ではほとんど出ない（印を付け忘れたエンジンを、プール 64 の `obscheck 3000 5 12000` は見つけなかった）。`discard_worlds` は、相手に Tunnel を3枚獲得させてから Militia を使わせて、その世界を作る。同じ誤りを、プール 64 の14組目で見つける（テスト `discard_worlds_leak_nothing`）。

## 受け入れた交換条件

- 状態は 19,880 バイトで、案 B の 2,860 バイトの約 7.0 倍である。内訳は下の「サイズの測り方」の表にある。代わりに、山札の位置、場の記録、保留効果、追加ターンの容量に、上限での扱いが決まり、入れ子の使用とその残る理由を表せる。複製の時間は「フレームの積みの大きさと、測った費用」にある。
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
- 回答済みの問い（Q-0003 から Q-0013、Q-0015 から Q-0021 など）は、答えのとおりにエンジンが動く。答えが「分からない」だったものは、エンジンが決めた規則を仮定として置いた。[docs/rules/open-questions.md](../rules/open-questions.md) で未回答なのは Q-0026（Royal Carriage が使い直した Throne Room の残り方）で、Q-0014 は、まとめて出す途中で Merchant が働く時の問いだけが答えを待つ。
- `types_of` と `cost_of` に、Inheritance、Trait、コストの減少を全部入れないと、選択の絞り込みと購入がずれる。
- 準備の拒否（容量の表）の `stack_bound`、`pending_bound`、`pinned_bound` は、準備が受け入れる `RUNS` の全行について導き、テストで測った最大と比べる。新しいカードを受け入れる単位は、行を足して式を確かめ、自己検査で測り直す。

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

- 自己検査: `engine/src/selfcheck.rs` が、王国ごとに対局を最後まで進める。毎手、`census` が準備の数と等しいこと、区画の不変条件（`Zones::violation`）、フレームの積みが準備の上限以内であること、保留効果の数、選択が残っていないこと、合法手のない決定がないことを確かめる。1手の間にターンが変わらなければ、手から数えた使用の数を、エンジンのこのターンの使用の数（`Turn::played`）と比べる。終わった対局では、エンジンの得点を札から数え直した値と比べる。エージェントは、一様な乱数（`Uniform`）と、払える中で最も高い札を買う（`Greedy`）の2つである。偶数番の対局は `Rules::auto_single` を有効に、奇数番は無効にする。打ち切りのターン数は自己検査の値で、エンジンの決まりではない。報告は、数と札の番号を除いて同じになる失敗をまとめ、それぞれの最初の対局を `failure game N:` の行に最大20行並べる。6番目の引数に対局の番号を足すと、その対局だけを遊び、失敗する対局は失敗までの毎手（選択、ログ、手札の枚数）を印字する。CI は `cd engine && cargo run --quiet --release --locked --example selfcheck -- 2000 200 1 1000` を動かす（`ci/checks/32-engine-games.sh`）。
- 再生: 自己検査は、全部の対局について、シードと記録した手から再生した最後の状態が元と等しいことと、途中の決定点で写した状態を別の手で最後まで進めても元の状態が変わらないことを確かめる（出力の行 `replay games=… replays_equal=… copies_independent=…`）。
- 準備の上限（容量の表の3行）: `stack_bound` は `setup.rs` の `stack_bound_of` が、ループの積むフレームから種類ごとに導く。`plan` は、テスト `each_hook_writes_the_frames_setup_counts` がフックを実際に動かして数え、上限が最も深い種類に従うことはテスト `the_stack_bound_follows_the_deepest_kind` が守る。自己検査は、測った最大が上限を超えれば失敗にする。値と測った最大は容量の表にある。
- Sea Trade は場の Action の数まで手札をまとめて廃棄する。廃棄を聞くもの（Tomb など）があれば、その数だけの窓が同時に立つ。`Kingdom::sea_trade_bound` は、王国の Action の札の全部（Supply の外の Will-o'-Wisp の山と、Inheritance があれば Estate も）を場に置いた場合の窓の数を、購入の決定の上に数え、使用の鎖の上限と大きい方をとる。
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
- `KingdomRule::generate` は `Result` を返す。Q-0001 の答えは「選び方は分からない」なので、`RatedKingdom` は `SetupError::RuleUnknown` を返す。`SetupError` に `NotRunYet`、`NotALandscape`、`Duplicate`、`RuleUnknown` を持つ。

## 観測、サンプリング、ログ（観測の単位）

`observe.rs` と `log.rs` が観測とログを書き、`obscheck.rs` とその例 `examples/obscheck.rs` が確かめる。`examples/caller.rs` は最後まで動き、CI でも動かす。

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

`Observation` は、見えないものを抜いた `State`（`masked`）と、次のものを持つ。大きさは 20,016 バイトである。

- `unknown`: 相手の札のうち、手札、捨て札、山札のどこにあるかが見る側に分からないもの（種類ごとの枚数）。手札と捨て札から印の分を引いたものと、見る側が見ていない山札の位置と、山札の未知の部分の合計である。これは公開の出来事だけで決まる。相手の手札、山札、捨て札を合わせた中身は、出入りが全部公開なので見る側に分かり、`unknown` はそこから印と見た位置を引いた残りだからである。
- `hidden_hand` と `hidden_discard`: そのうち手札と捨て札にある枚数。
- `own_unseen`: 自分の山札のうち、自分が見ていない位置（シャッフルで固定された位置）の種類ごとの枚数。
- `unreached`: 見る側の知らない札を名指しうるのに隠さなかったフレームの欄の数（統合の単位。「フレームが持つ札と二つの世界の検査」）。

`masked` では、相手の手札と捨て札は印の分だけ、相手の `selected` は空、相手の山札の未知の部分は空になり、見る側が見ていない山札の位置は、誰が見たかを残して種類を番号 0 に置き換える。読む側は `size`、`known`、`deck_position`、`unknown` で読み、置き換えた種類を読まない。`step` は `State` しか受け取らず、`masked` は外から読めないので、観測を進めることはできない（`observe.rs` の `compile_fail` の文書テスト）。数値の符号化は、まとめて進める環境の単位が持つので、`encode` と `FEATURES` は外した。

### サンプリングの「一様」の意味

`Observation::determinize(chance)` は、`unknown` の札を1枚ずつ区別できる札とみなし、一様な順で、相手の手札の空き、捨て札の空き、見る側が見ていない山札の位置（上から）、山札の未知の部分へ配る。自分の見ていない位置には、`own_unseen` を一様な順で配る。観測と矛盾しない配り方は、札を区別した時、どれも同じ確率になる。1枚配るたびに、`Chance::card` に残りの札を聞く（`DrawKind::Deck`）。

サンプルが無視する知識は2つある。相手の過去の選択から推せること（範囲の外）と、公開された偶然の結果（`Chance` が捨て札の一番上に選んだ札）が、配り方ごとにどれだけ起きやすいかである。本当の事後分布なら、どちらにも重みを付ける。

### ログと再生

- ログの位置づけ: `GameLog` は、全部の形も、引いた札を抜いた形（`card: None`）も、対局の完全な記録である。両方のプレイヤーの選択を全部持つ。プレイヤーが人に見せずに答えたことと、公開の行いなしに過ぎる決定での選択も入る。再生と、開発者が対局を読むために使う。プレイヤーにも、エージェントにも、そのプレイヤーが知っていることとして渡さない。プレイヤーが知ってよいことは `Observation` だけである。一人のプレイヤーが見てよいログは、この単位で定義しない。それを最初に要る単位（履歴をモデルに渡す単位、またはサイトのログと合わせる単位）が定義し、下の世界の組で確かめる。
  - 私的な情報を持つ出来事の種類（カードの文面は書かない）。どれも、観測は同じで、ログだけが違う世界の組がある。
    - 反応を出さなかった答え。反応の札を持つが見せなかった世界と、持たない世界で、観測は同じだが、ログには反応の窓での相手の選択（Stop）が片方にだけある。
    - 引いた Action を手札に残した答え（Library の問いでの Stop）。山札の一番上が Action の世界と、そうでない世界で、観測は同じだが、ログには持ち主の選択が片方にだけある。
    - 何枚かを一度に捨てる時の、一番上より下の札（Militia と Cellar）。一番上が同じで、下が違う世界で、観測は同じだが、ログには捨てた札の名前がある。
    - 手札や捨て札から山札の上へ置いた札（Harbinger と Artisan）。置いた札が違う世界で、観測は同じだが、ログには札の名前がある。
  - 観測が忘れることとログが覚えることの違いは、下の「止まった決定が相手に教えること」の表の、決定があること自体が示すことと同じ源から来る。まとめて進める環境の単位が、観測を作る決定点を選ぶ時、見てよいログにも同じ規則が要る。
- `Event` は、選択（`Choice`）、山札の札（`Drew`）、捨て札の一番上（`Top`）、Boon と Hex と Obelisk の山（`Fate`）である。`Chance::card` は `DrawEvent::kind`（`DrawKind::Deck` と `DrawKind::Top`）で2つを分けて聞く。`Script` は、一番上を聞かれた時に山札の札を答えず、`Mismatch::Event` にする。
- `Drew` と `Top` は札を持たなくてよい（`card: None`）。札のない出来事は、そこで札が決まったことだけを言い、`Script` は別の乱数（`fallback_seed`）で答える。別の乱数は、ログにある結果でも毎回1回進める。そのため、シード `s` の乱数で記録したログは、`fallback_seed` が `s` なら、どの結果を抜いても同じ対局に戻る。別のシードでは、ほぼ最後まで届かない。PR 18 のレビュー役が、引きの3つに1つの札を抜き、別のシードで再生した 2,000 局は、1 局も最後まで届かなかった。止まった所は、ログの札が埋めた山札にない（`Mismatch::Draw`）が 1,492 局、選択が合法でなくなった（`Mismatch::Choice`）が 473 局、出来事の種類が合わない（`Mismatch::Event`）が 35 局だった（レビュー役の追跡しないテスト、シード 70000 から 71999）。この単位の数は下の「確かめたこと」にある。
- 痕跡なしに抜けた引きは、同じプレイヤーの次の引きと区別できない。人の対局のログは一人のプレイヤーの視点で書かれたログで、`GameLog` とは別のものである。再生の前に、相手の見えない引き1枚ごとに `Drew` を1つ置き、その札を後の公開の出来事（使った札、捨て札の一番上、公開）から埋める必要がある。別の乱数で埋めると、上のとおり、ログにある札を山札が持たずに止まる。別の乱数は、シードで記録したログを、札を抜いても再生できるようにするだけである。サイトのログを読む道具は後の作業である。
- `replay` は、最初に合わないところを、`events` の中の位置で返す。ログの札がその時点の山札にない（`Mismatch::Draw`）、出来事の種類、プレイヤー、決める人が違う（`Event`）、選択が合法でない（`Choice`）、ログと対局の長さが違う（`Length`）。
- 乱数の源は `DrawEvent::kind` を新しく読めるが、`Rng` は読まない。同じシードの対局は前と同じになる（下の自己検査の数）。

### 確かめたこと

テストはシードを固定しているので、同じ結果になる。

- 二つの世界（漏れがないこと）: 各組は王国、ルール、見る側を共有し、両方の世界で同じ手を選ぶ。見る側の札は両方の世界に共通の乱数から、相手の山札の札は世界ごとの乱数から来るので、相手の手札と山札の並びが違う。相手の手は、両方の世界で合法なものから選ぶ。相手の捨て札の一番上は、捨てた札の中で最も小さい種類にした（比べられる手数を延ばすため）。`obscheck.rs` の `visible` が `observe` を使わずに本物の状態から読む見える区画が等しい間、観測が等しいことを確かめ、最初に違った所で観測も違うことを確かめる。ターン、トークン、保留効果などの公開の数（`counter_differing`）は、区画とは別に読む。これらは公開の出来事でしか変わらないので、見える区画が等しい間に1つでも違えば、隠れた札が公開の数に入ったことになり、検査はその数の名前を挙げて落ちる。
- 一つの観測から引いた二つの世界: `obscheck.rs` の `sampled_worlds` は、対局を 0 から 159 手のどこかまで進め、一方の観測を2つのシードで determinize し、どちらの観測ももとの観測と等しいことを確かめてから、2つを上と同じやり方で進める。相手の隠れた札、相手の見ていない位置、自分の見ていない位置が、初めから配り分けられている。終わった対局で止まった組は数えない。テスト `two_samples_of_one_observation_observe_the_same_until_the_viewer_can_tell_them_apart` は 300 組で同じことを確かめる。
- 観測の読み手が全部の札を数えること: 往復の検査は、毎手、両方の見る側について、`known` が区画に置く札と `unknown` が置かない札の和が種類ごとに準備の数と等しいこと、置かない札の数が、相手の手札、山札、捨て札で `size` が数えて `known` が置かない場所の数と等しいことを確かめる。Possession の廃棄の札は、`Zone::PossessedTrash` で読み、この式に入る。
- 何も隠さないこと: 上の表の事実ごとに、観測がそれを持つことを確かめるテストが `observe.rs` にある（名前は `the_` で始まり、事実を言う）。相手の手札と捨て札の枚数に隠れた札が入ること（`the_size_of_the_other_player_s_hand_and_discard_pile_counts_their_hidden_cards`）、相手が選んでいる途中の札が見えず、持ち主と、そのターンを操る見る側には見えること（`the_other_player_s_selection_is_hidden_unless_the_viewer_controls_the_turn`）、相手だけが見た位置の札が見えないこと（`a_position_only_the_other_player_looked_at_hides_its_card`）。相手が手札を見せた時と、違う札を使った時に観測が変わることも確かめる（`the_observation_changes_when_the_viewer_learns_something`）。シャッフルで固定された位置は、両方のプレイヤーに見えない（`a_position_a_shuffle_fixed_is_unknown_to_both_players`）。
- 一様であること: テスト `determinize_deals_every_consistent_assignment_uniformly` は、相手の手札、捨て札、固定された山札の位置、山札の未知の部分、自分の固定された位置のどれにも隠れた札があり、相手の手札に印のある札が、相手の山札に見る側が見た位置がある小さな対局で、観測が許す配り方を全部数え上げ、札を区別した時の確率を求める。固定したシードで 120,000 回 determinize し、全部の配り方が出て、どれも期待値から標準偏差の 5 倍以内にあり、許されない配り方が出ないことを確かめる。正しい実装がこのテストに落ちる確率は、正規近似で1つの数あたり 5.7e-7、和の上界で 16 × 5.7e-7 = 9.1e-6 以下である（計算、シードの選び方についての値）。許される配り方の一覧は、観測の `unknown` などから数える。テスト `the_deals_allowed_are_the_completions_that_observe_the_same` は、本物の状態から候補の状態を全部作り、観測が等しくなるものを集め、一覧と確率が一致することを確かめる。

### 決めたことと限界

- ログは観測ではない。`GameLog` は両方のプレイヤーの全部の選択を持ち、観測が忘れる私的な答えを覚えている。プレイヤーにもエージェントにも渡さない（上の「ログと再生」）。
- 止まった決定の種類は、両方に見える。`Rules::auto_single` が有効だと、相手の決定があること自体が手札を映す（Action の決定があれば、手札に Action がある）。これはルールではなくエンジンの決まりから来る。二つの世界の検査は、決定の違いを見る側に見える違いとして扱う。まとめて進める環境の単位が、相手の決定点で観測を作るかを決める。
- 観測は、フレームのスタックを欄ごとの宣言に従って写す。フレームは相手の見ていない札を持ってよく（F6）、見せる相手を欄ごとに宣言する（下の「フレームが持つ札と二つの世界の検査（統合の単位）」）。
- 印は、相手が証明できることの下限である。シャッフルは、相手が捨て札について知っていたことを未知に戻す（区画の単位の「待てるもの」）。そのため、覚えていれば分かることを観測が持たないことがある。漏れはない。
- 自分の山札の、シャッフルで固定された位置が何回かのシャッフルにまたがる時、どの位置がどの回のものかは区別しない（エンジンが持たない）。今のカードでは、固定された位置は同じ引きの中で全部引かれ、決定点に残らない。
- Possession のターンに操る人が相手の手札を見ることは、観測が直接決める。区画の印は、ターンの始めの手札に付かない。
- 二つの世界の検査の「見えるもの」（`obscheck.rs` の `visible`）は、手順から公開の出来事を読む（下の節）。

## プレイヤーが見るログ（見えるログの単位）

一人のプレイヤーが見てよいログ `PlayerLog` は `engine/src/view.rs` にある。エージェントに渡すのは `Observation` と `PlayerLog` で、`GameLog` は渡さない。

### 形と作り方

- `PlayerLog` は `GameLog` と別の型で、見る側（`viewer`）と `Entry` の列だけを持つ。`GameLog::seen_by(viewer)` が作る。片方を受け取るコードは、もう片方を読めない。
- `GameLog` の出来事は選択と偶然の結果だけで、何が動き、誰が見たかを持たない。そこで `seen_by` は対局を再生し、その間にエンジンが報告する行い（`Journal`）から作る。エンジンは、`Zones::apply` で札を動かすたび、`Zones::enter_play` で札を場に出すたび、札をその場で使うたび（Throne Room の2回目以降の使用と Royal Carriage の再使用は `EngineFrame::NextPlay` と `Step::Replay`、Band of Misfits と Overlord が Supply の札を置いたまま使うのは `Step::PlaySupply`。`turn.rs` の `played_in_place`）、Boon と Hex をめくるたび、準備で Obelisk の山を引くたびに、渡された `Chance` の `journal()` に行いを1つ書く。`journal()` の既定は `None` で、その時エンジンが足すのは、1 回の移動、1 回の場に出す行いにつき `journal()` の呼び出し 1 回（動的な呼び出しで、`None` を返すだけ）と、その `Option` の判定だけである。区画の写し、確保、文字列の組み立てはない。呼び出しそのものは `Chance` の中に記録があるので、なくせない。この費用を `speed play 31 10000 1 7` で測った（1 スレッド、同じ状態で 3 回ずつ、呼び出しを外した写しと交互ではなく続けて）。1 秒あたりの決定は、呼び出しがある時 927,346、931,057、931,898、外した時 935,860、940,944、948,056 で、差はおよそ 1%。`State` には何も足していない（`Copy` のまま、大きさも同じ）。記録を `GameLog` の横に別に持つ形は取らなかった。再生は `GameLog` だけで決まるので、再生しながら読めば、記録と食い違うことがない。`GameLog` の公開の形は変わらない（`seen_by` を足しただけ）。
- `Journal` も公開の型だが、外から読む関数を持たない。読むのは `seen_by` と、自己検査の記録が行いを起きた順に読む `in_order_seen_by` だけで、後者をプレイヤーに渡さない。
- 1 手（一つの決定から次の決定まで）の行いのうち、同じプレイヤーの同じ動詞は、最初の位置に 1 つの項目にまとめる（札は並べ替え、枚数は足す）。手をまたいでも、隣り合う同じ項目はまとめる。ただし、前の項目の一番上（`top`）がその項目の札に出ていない時は、まとめると見た札が消えるので、別の項目のまま残す（`append`）。観測は、1 手で同じ区画に入った札の順も、Throne Room で 2 回使った Bandit がどの札をどちらで公開したかも持たない。二つの世界の検査は、まとめる前の形で、まさにこの違いで落ちた（相手の Possession のターンに引いた 2 枚の順、Bandit が公開した 2 枚の順、Throne Room の Bandit の分け方）。
- 1 手の中の移動の項目は、まとめた後で、動詞の固定の順（`view.rs` の `rank`、順を書いた 1 か所）、同じ動詞ならプレイヤーの順に並べる。行いの起きた順にも、動詞の最初の行いの位置にも従わない。Throne Room で 2 回使った Bandit は、Silver を 1 回目で廃棄する世界と 2 回目で廃棄する世界で、廃棄と捨てる項目の順が逆になる。観測はどちらの回かを持たないので、最初の行いの位置に置くと、観測が等しい二つの世界でログが違ってしまう（`obscheck 3000 5 60000 20262001 1000` の 16248 組目で見つかった。CI の大きさ 500 組には届かない）。順は、1 つの動詞の普通の 1 回の行いが読める順にした（Clean-up、シャッフル、引く、見る・公開、廃棄、獲得、捨てる、山札に置く）。
- 1 手の項目の並び（`sort_moved`）: 位置を持つ項目（札を使う項目、Boon と Hex の項目、Obelisk が山を引いた項目）が先に、エンジンが行った順に並び、その後にまとめて並べた移動の項目が続く。使うこと、Boon と Hex、Obelisk の引いた山は公開なので、その順も公開である。移動の項目を使う項目の間に戻すと、隠れた札の中から見つけた札を使うカード（公開や山札の上から札を見つけて使う）では、その位置が隠れた札の並びで変わりうるので、後ろにまとめる。確かめる手は（`view.rs` のテスト `a_step_s_plays_come_first_in_the_engine_s_order_then_its_moves` の 3 つの手：Throne Room で Village、Throne Room で Bandit、Overlord で Supply の Smithy）。

### 表（相手が見るもの）

規則は `view.rs` の `row` の 1 か所にある。札を知る人は、移動の見え方（`Move::vis`）が決める。公開の移動は全員、持ち主だけが見る移動と何枚かを一度に捨てる移動は持ち主と、その持ち主のターンを操る人、隠れた移動（シャッフルなど）は持ち主だけである。札を知る人は項目を全部見る。それ以外の人が見るものを次の表に書く。

| 行い | 札を知らない人が見るもの |
|---|---|
| 選択 | 見る側自身の選択が項目になる。相手の選択は、Wishing Well で名指す札（口に出す）だけが項目になり、ほかは項目にならない（反応を出さない答え、Library で札を残す答え、財宝をまとめて出す答えも）。どの選択が両者に見えるかは `view::shows_choice` の1か所で決まり、ログの再生と二つの世界の検査が同じ関数を使う |
| 引く、山札を見る、手札から山札に置く、捨て札から山札に置く、捨て札を調べる | 動詞、誰の札か、枚数。捨て札が変わった時は、その一番上。捨て札から山札に置いた札が一番上だった時は、その札の名前も |
| 何枚かを一度に捨てる（Clean-up、Militia、Cellar、Sentry の 2 枚） | 動詞、枚数、捨て札の一番上 |
| シャッフル、山札全部を捨て札へ、脇の札を山札に混ぜる | 動詞、枚数。捨て札の新しい一番上（捨て札が変わった時。山札全部を捨て札へ、の時） |
| 見た札を山札の上で並べ替える（`PlaceKnown`） | 何も見えない。順は秘密の選択である |
| 公開、獲得、廃棄、表向きの捨て札、場を離れる、場から山に戻る（Reckless、`Verb::ReturnFromPlay`）、脇に置く、Inheritance | 全部（札の名前） |
| Event を買う（`Entry::Bought`） | 全部（誰が、どの Event か）。獲得の項目はない |
| 札を使う（`Entry::Played` と `Play`：場に出す、場にある札をもう一度使う、Supply の札を置いたまま使う）、Boon と Hex、Obelisk の引いた山 | 全部。State を取る、返す（`Entry::State`）のも同じ。使用は、どの使い方か、Supply から使った時はその札も。Supply から使った札を使ったのは、その前の使う項目の札である（Supply の札を使うのはその札の指示で、自分の使用の直後に走る） |

数について: シャッフルと捨て札を調べる行い（Harbinger）の枚数は、その時の捨て札の枚数である。観測がすでにその枚数を持つ（相手の捨て札は `Observation::size(Zone::Discard(p))`、中身は `masked` の区画の大きさに隠れた枚数の欄 `hidden_discard` を足したもの）ので、ログは新しいことを足さない。

Possession のターンでは、所有者（ターンを操る人）が、操られる人の手札の札、引いた札、山札で見た札、Clean-up で捨てた札を全部見る。シャッフルなど隠れた移動の札は見ない（Q-0010、選択肢 A）。選択は所有者のものなので、所有者のログに入り、操られる人のログには入らない。操られる人は、自分の札の動きを全部見る。

### 確かめたこと

- 漏れがないこと: `obscheck.rs` の二つの世界の検査の 6 つ（`two_worlds`、`sampled_worlds`、`hand_worlds`、`possessed_worlds`、`throne_worlds`、`discard_worlds`）は、1 手進めるごとに、その手で見る側のログに足す項目を両方の世界で作り、観測が等しい手では項目も等しいことを確かめる。比べた数は各行の終わりの `logs_compared` である。
- 作った 4 組（`view.rs` のテスト）: 反応を出さなかった答え（Moat を持つ世界と持たない世界、Witch）、Library で残した札（Village と Estate）、一番上より下の捨て札（Militia で Silver か Gold を捨てる）、山札に置いた札（Artisan で Silver か Gold を置く）。どの組も、見る側の次の決定で観測とログが等しく、隠した札を見せる植えた誤りの下ではログが違う。
- 失うものがないこと: 見る側自身の札の項目は、全部の札を知る人が見る項目と等しく、見る側の選択は全部、順に入る（`the_log_a_player_sees_holds_each_act_of_its_own_in_full`）。相手の選択は Wishing Well の名前のほかにないので、見る側のログだけから対局を再生することはできない。そこで、自分の行いが欠けないことを確かめる形にした。
- 見る側が見た捨て札の一番上は、2つの場合を除いてログに残る。捨て札の一番上の札を使った時（Vassal）に出る新しい一番上は、観測と見た印には届くが、ログには使った札だけが残る。もう1つは、Courier が一番上の種類の最後の1枚を捨て札から使った時で、同じようにログには使った札だけが残る。1 手ごとにも、手をまたいでまとめた対局全体でも、起きた順の行い（`in_order_seen_by`）と比べる（`the_log_keeps_every_top_the_viewer_saw`）。
- 再生から作ったログが、対局を進めながら作ったログと等しい。引いた札の 3 つに 1 つを抜いた `GameLog` からも同じログになる（`the_log_a_player_sees_is_derived_from_the_game_log_exactly`）。

### ログが持たないもの

次を、ログは意図して持たない。少なく見せる側の読みである。どれも、見る側が隠れた札について推論できることを変えない。この論拠はレビューの読みで、機械で確かめてはいない。確かめているのは、観測が等しい二つの世界でログが等しいこと（上の二つの世界の検査）だけである。

| 持たないもの | 理由 |
|---|---|
| 1 つの項目の中の順（公開、獲得、捨てる、Possession で見た引いた札）と、Throne Room で 2 回使った札のどちらがどの札を取ったか | 観測が、1 手で 1 つの区画に入った札の順も、2 回の使用の分け方も持たない。持つと、観測が等しい世界でログが違う |
| 1 手の中の項目の順（上の固定の順） | 同じ理由。順は、隠れた札の並びで変わりうる |
| 1 手の途中で捨て札の一番上に出て、手の終わりには覆われたか取り去られた札の、出た順と、どの行いが出したか | 見る側はその札を見たので、行いの項目の札（`cards`）に出ていないものを、プレイヤーごとの 1 つの項目（`Entry::Covered`）が種類の順に持つ。順と行いは、観測が持たないのと同じ理由で、持たない。手の終わりの一番上（`top`）は、捨て札を最後に変えた行いの項目だけが持つ |
| 札を獲得した行き先、廃棄や捨てた札の出どころ | 項目は何が動いたかを持ち、動いた先と元の区画の細かさは持たない。見る側が分かるのは、公開の札の名前と枚数までで、隠れた札の名前は足されない |
| Debt を返したこと | 札が動かない。返すと答えた選択（`Choice::PAY_DEBT`）は、返した人自身のログにだけ選択として入り、相手のログには何も入らない。Debt とコインの数は観測が持つ公開の数で、ログはこの公開の事実を落とす |

### 決めたことと限界

- Sentry の札は、2 枚の運命を言い終えてから動く。廃棄する札を一度に、次に捨てる札を一度に動かす（Q-0009）。2 枚とも捨てるなら、相手は枚数と一番上だけを見る。1 枚だけなら公開で捨てる。1 枚目を廃棄すると答えた時は、尋ねている 2 枚目が山札の位置の一番上に来るように入れ替える（`Plan::swap_looked`）。観測の行が、尋ねている札をその位置で示すためで、ゲームの出来事ではない。
- どちらのログにも項目がないもの: ターンの始まり、+Action などの数、購入と獲得の区別。どれも観測が持つか、観測から分かる。少なく見せる側の読みである。
- 1 手の中の移動の項目の順は、上の固定の順で、実際の順と違うことがある（Clean-up の中で引く、シャッフルする、引く。Cellar は捨てた後に引くが、ログは引く、捨てるの順）。レビューの指摘で、順は 1 手の中の行いの順に依らない固定の順にした。
- 二つの世界の検査は、1 手ずつ項目を比べる。見る側が違いに気づくと組は終わるので、気づく手そのものは比べない。気づく時にだけ起きる漏れは見つからない。表の行は、どれも前後の文脈に依らないので、漏れる行はほかの手でも見つかる（植えた誤りはそれで見つかった）。
- 範囲の外: Python の束縛、ネットワーク向けのログの符号化、まとめて進める API。

### 使う項目で確かめたこと
- Supply から使った札が観測に残るのは、ターンの使用の数だけである（テスト `a_supply_play_read_before_the_turn_ends_is_observed_through_the_play_counts`。Village と Harbinger では観測の `turn` が、+Action の数と使用の数で違い、使用の数だけでも違う）。そのターンの中では、Overlord や Band of Misfits が何として使ったかを観測が持つ。次のターンが始まると消える（`supply_pair`、Overlord と Band of Misfits）。

## 基本セットの単位で確かめたこと

基本セットの王国カード 26 種は、準備が受け入れ、全部動く。ほかのカードは、準備が名指しして拒む。

- ルールのテスト: 26 種の各カードのファイルに、確かめたルールブックのページをコメントに書いたテストがある（合わせて 126 個。`grep -c '#\[test\]' engine/src/cards/dominion/*.rs`）。書いた順の効果、各決定の合法手と拒む手、見る、公開する、隠す札について誰が何を知るか、山札、捨て札、手札、Supply の山が空か足りない時を確かめる。カードをまたぐテストは、Throne Room を Throne Room、Militia、Library、Sentry、Vassal、Moat に使うもの、Moat を4つの Attack それぞれに見せる時と見せない時、手札や山札が空の相手への Attack、2枚の Merchant と最初の Silver、Vassal がアクションとアクションでない札をめくる時、Library の途中で山札が尽きる時、勝利点カードのない手札への Bureaucrat、財宝を 0、1、2 枚めくる Bandit、9、10、29 枚の Gardens である。
- 1つしか手のない決定のループ（A1）: テスト `a_game_of_forced_choices_returns_to_the_caller_and_replays` は、両方のプレイヤーの札が1枚もなく、Copper と Curse の山が空の対局で、`step` が毎回2ターン以内に戻り、同じ状態、乱数、手から再生すると等しい状態になることを確かめる。A1 を外した写しでは、このテストは 60 秒を超えて戻らなかった（`cargo test` の `has been running for over 60 seconds` の表示を見て止めた。1回）。テストのビルドの実行のループの回数の上限で、A1 が働かない写しでもこのテストは止まらずに失敗する。

## 基本セットの単位で決めたこと

- 窓の源の解決（`turn.rs` の `fire`）: 窓が選んだ源を、窓の下のフレームから `Fired` を作って解決する。手札と場の札のトリガーは、窓が候補に挙げたトリガー（`Window::card_trigger`、同じ時点で札のある区画の最初のもの）を動かす。保留効果は1つ分を表から取り（`Pending::take_one`）、その `later` のフレームに `Fired` を渡す。ランドスケープの源は「Tomb と Pooka の単位」、State の源は「Werewolf、Hex、State の単位」に書く。酒場マットの札の源は、Ratcatcher の単位で書いた（「Ratcatcher の単位で決めたこと」）。
- Attack の相手のループ（`card.rs` の `EachOther::resume`）: 攻撃した人の左から順に、この使用で影響を受けない印のない相手の `Victim::hit` を動かす。2人戦なので相手は1人で、ループの残りを積むことはない。印は場の札でなく使用（`Me::spares`）が持つので、使った札が、その使用の前や途中に、自分の指示、Way、ほかの札のどれで場を離れても、見せた Moat はその使用に効く。使用は印のない `Me` で始まるので、Throne Room で2回使われた Attack の2回目には、1回目の印が効かない（推論、Q-0013）。
- 1つしか手のない決定のループ（`docs/rules/turn-structure.md` の A1）: 決定を1つも返さなかったターンの次のターンでは、最初の決定を手が1つでも返す。統括の裁定に従った。`Turn` に2つの印を足した。状態だけで決まるので、再生は変わらない。
- 何枚かを一度に動かす手順の窓（同 W8）: その時点で働きうるものが対局にある時だけ、札ごとの窓を開く（`turn.rs` の `listens`）。基本セットには捨てる時と廃棄する時に働くものがないので、Cellar が何枚捨ててもフレームは増えない。
- 準備の3つの上限（容量の表）: `RUNS` の行に、フックが書くフレームの数（`plan`、テストがフックを動かして数える）、続きが積むフレームの数（`cont`、行のコメントに導き方）、窓で解決された時に書くフレームの数（`fires`）を持たせた。別の札を使う種類は、札1枚ごとに、フレームの積みに1段、固定される場の記録に3つを足す。保留効果の上限は `later` の変種の数にプレイヤーの数を掛ける。`later` の数は `frames!` が数えるので、手で数えない。
- 自己検査: 王国は 26 種から 10 種を一様に選ぶ（Dominion2nd の PDF 3 ページ目の 10 山）。得点の数え直しに Gardens を入れた。使用の数の確認は、手から数えた数と、エンジンの使用の数にスタックがまだ負っている使用（Throne Room の2回目、まとめて出すモードがまだ出していない財宝）を足した数を比べる。確認の関数を差し替えられるようにし、`run` が各確認を呼んで数えることと、`replay_check` が等しくない再生と等しくない1手を報告することをテストした（PR 16 の第2回のレビューの S3、S4）。`replay_check` の説明に、確かめるのは1手が状態と乱数の関数であることで、写しの独立ではないと書いた（S5）。
- テストの道具（`selfcheck.rs` の `kit`）: カードのテストは、準備を通した対局で、手札、山札の上、山札の残り、捨て札を移動で並べる。手札と山札の上は山札を通して置くので、相手には見えない。区画の見た印は、テスト専用の読み取り（`Zones::seen_by`、`Zones::discard_top`）で確かめる。
- まとめて出すモード: 場の記録に空きがなく `Step::Play` が札を場に出せない時、その使用の下で待つ `PlayAll` を取り除き、財宝を手札に残して `step` が戻る（テスト `play_all_stops_when_no_in_play_record_is_free`）。

## フレームが持つ札と二つの世界の検査（統合の単位）

基本セットの対局で観測を正しくし、二つの世界の検査を対局の終わりまで動かすための仕組みである。

### フレームの欄ごとの宣言

フレームは、相手の見ていない札を持ってよい（F6）。Library の `Skip` は引いたばかりの札を持ち、宣言なしに写すと相手の観測にその札が出る。

どのフレームの型も、札を名指すか札から決まる欄ごとに、誰が知ってよいかをコードで宣言する。観測はその宣言どおりに隠し、サンプリングは隠した欄を埋め戻す。

漏れの再現: テスト `the_card_library_drew_is_hidden_from_the_other_player`（`observe.rs`）は、P0 が Library で Village を引いた対局と Smithy を引いた対局で、P1 の観測が等しいことを確かめる。この漏れがあると、`assertion left == right failed: P1 did not see which Action was drawn` で落ち、2つの観測のスタックに `Skip { owner: Player(0), card: Slot(8) }` と `Skip { owner: Player(0), card: Slot(9) }` が出る。

### 仕組み

- `frame::Holds`: どのフレームの型にも要るトレイトで、札を一部のプレイヤーしか知らない欄を、1欄に1回、`frame::Hidden` に渡す。`frames!` はカードの止まる構造体ごとにそれを呼び、登録表（`registry!`）はカードごとに呼ぶ。宣言のない構造体はコンパイルできない。`EngineFrame` の実装は、変種と `Step` の変種の全部を、欄の名前を書いて照合するので、変種か欄を足すと、ここで宣言するまでコンパイルできない。
- `holds!`: カードのファイルで、止まる構造体の欄を1つずつ、3つのどれかとして書く。最初の並びは、型が全員に同じことを言う欄（`frame::Public` を実装する型。`Player`、`u8`、`bool`、使用を表す `Me`）。`cards` は、札を名指すか札から決まるが、全員が知る欄。`drawn` は、`owner` の欄のプレイヤーが引いたばかりの札で、書いた型を持つ。パターンが全部の欄を名指すので、欄を足すと宣言するまでコンパイルできない。`Slot` と `Cost` は `Public` を実装しないので、最初の並びに書くとコンパイルできない。基本セットの外のカードのファイルにも、コンパイルが通る宣言を書いた（下の「基本セットの外のカード」）。
- 観測（`observe.rs` の `Mask`）: `drawn` の欄を、持ち主でも持ち主のターンを操る人でもない見る側から隠す（種類を番号 0 に置き換える）。保留効果の `later` のフレームは、`frames!` が大きさ 0 に保つので札を持てない。
- 届かない欄（`Hidden::unreached`）: 見る側の知らない札を名指しうるが、準備が受け入れるカードの対局では決定の下に来ないフレームの欄。観測は隠さずに数え（`Observation::unreached`）、観測の検査は、往復のたびと二つの世界の各手で、数が 0 でなければ落ちる。テスト `a_frame_field_declared_unreached_is_counted_and_fails_the_round_trip`（`obscheck.rs`）は、届かない欄のある 14 のフレームを手で決定の下に置き、どれも 1 と数えられ往復が落ちること、届かない欄のない 8 つは数えられないことを確かめる。

### 表

札を名指すか札から決まる欄ごとに、誰が知ってよいかを書く。ページは、断りがなければ Dominion2nd の PDF のページである。

| フレーム | 欄 | 知ってよい人 | 出典か仮定 |
|---|---|---|---|
| Library `Skip` | `card`（引いたばかりの Action） | 持ち主と、持ち主のターンを操る人と、その札の山札の位置を見ていた人（試金石の第1群の単位、`Own::drawn_seen`） | Dominion2nd p.13（Library は札を1枚ずつ見て手札に入れるか脇に置く）、p.9（手札の中身は非公開）、Dominion-Alchemy-Rules p.5（操る人は手札を見る）。`drawn` |
| Way of the Rat `DiscardTreasure` | `copy`（Way に使った札の種類） | 全員 | Way を使った札は場にあり公開（Dominion-Menagerie-Rules p.3）。`cards` |
| Vassal `PlayIt` | `card`（山札から表向きに捨てた札） | 全員 | p.14（Vassal）、`zones.rs` の `Move::DiscardFromDeck` は公開。`cards` |
| Chariot Race `Shown` | `mine`（引いて公開した札） | 全員 | 公開した札は両者が見る。`cards` |
| Mine `GainTreasure` | `cap`（廃棄した財宝のコスト + 3） | 全員 | p.8（廃棄置き場は表向き）。`cards` |
| Hunter `Next`、`Take` | `taken`（公開した札のうち手札に入れると決めた札） | 全員 | 公開した札。`cards` |
| Modify、Carpenter の `GainUpTo`、Modify `Choose` | `cap`、`trashed`（廃棄した札から決まる） | 全員 | 廃棄置き場は表向き。`cards` |
| Barbarian `Cheaper` | `trashed`（山札の上から廃棄した札） | 全員 | 廃棄置き場は表向き。`cards` |
| Remodel `GainUpTo` | `cap`（廃棄した札のコスト + 2） | 全員 | p.8。`cards` |
| First Mate `Next` | `name`（使うと決めた名前の札） | 全員 | 直前にその名前の札を表で使っている。`cards` |
| Enlarge `GainUpTo` | `cap`（廃棄した札のコイン + 2 と、Potion の有無） | 全員 | p.8（廃棄置き場は表向き）。`cards` |
| Transmogrify `GainUpTo` | `cap`（廃棄した札のコスト + 1） | 全員 | p.8。`cards` |
| Throne Room `Choose`、Sentry `FateOf` と `Order`、各 Attack の `EachOther` | `me`、`attacker`（使った札） | 全員 | p.9（場の札は公開）。型 `Me` が `Public` |
| Sentry `FateOf` | `first`（1 枚目の運命。1 枚目を尋ねている間は無い） | 全員 | 2 枚目を尋ねる時、札はまだ動いていないので、1 枚目の運命が札より先に見える（下の「検査がまだ読まないこと」）。2 枚目の答えの後に、廃棄と捨てるは公開で動く（p.8）。型 `Fate` が `Public` |
| Militia `DiscardDown` | `excess`（手札 − 3） | 全員 | p.9（手札の枚数は公開）。型 `u8` |
| Remake `GainExactly` | `cost`（廃棄した札のコスト + 1） | 全員 | p.8（廃棄置き場は表向き）。`cards` |
| Horn of Plenty `Choose` | `cap`（使った時の場の名前の数） | 全員 | p.9（場の札は公開）。`cards` |
| Jester `Who` | `card`（山札から表向きに捨てた札） | 全員 | `Move::DiscardFromDeck` は公開。`cards` |
| Advisor `DiscardOne` | `shown`（見せた枚数） | 全員 | 見せる札は両者に表向き（CornucopiaGuilds-2024 p.4）。型 `u8` |
| 基本セットのほかの止まる構造体 | `owner`、`victim` だけ | 全員 | プレイヤー |
| Upgrade `GainExactly`、Swindler `Swap` | `cost`（廃棄した札のコスト。Upgrade は +1） | 全員 | 廃棄は公開（IN p.6）。`cards` |
| Replace `GainUpTo` | `cap`（廃棄した札のコスト + 2） | 全員 | 同上。`cards` |
| Pawn `Second` | `first`（1つ目に選んだ指示） | 全員 | 2つを選んでから行う（IN p.5）。選択は口に出す（[intrigue.md](../rules/cards/intrigue.md)、Q-0267）。`cards` |
| Wishing Well `Shown` | `name`（名指した札） | 全員 | 名前は口に出す（IN p.6）。`cards` |
| Gamble `PlayIt` | `card`（山札から表向きに捨てた札） | 全員 | `Move::DiscardFromDeck` は公開。`cards` |
| Enhance `GainUpTo` | `cap`（廃棄した札のコスト + 2） | 全員 | 廃棄置き場は表向き。`cards` |
| Populate `Next` | `done`（獲得を済ませた山） | 全員 | 獲得は公開。`cards` |
| エンジン `Window` | `about` の `Moved(card)`（獲得、廃棄、1枚の捨て札の札） | 全員 | p.5（購入は獲得）、p.8 |
| エンジン `Window` | `when` が捨てる時の `Moved(card)` | 届かない（`unreached`） | 何枚かを一度に捨てる時の札は隠れる（p.7）。その窓は捨てる時に働く札がある時だけ開き、準備が受け入れる札にはない |
| エンジン `Window` | `used`（解決した手札と場の源） | 全員 | 手札の源は Moat だけで、解決で自分を公開する（p.13） |
| エンジン `Fire` | `Source::Card`（選んだ源の札） | 届かない | 窓が選んだ源は、すぐに解決する。決定を尋ねる源は基本セットにない |
| エンジン `Deliver` | `Outcome::card`（手順が動かした札） | 廃棄と獲得は全員、ほかは届かない | 間に開いた窓の決定の間、フレームが持つ（Scrap と Treasure Map の廃棄と、Locusts が廃棄した札に働く Tomb）。窓を開く移動は全部公開で（`turn.rs` の `moved_with_window` が確かめる）、廃棄と獲得は札を表で動かすので、`shown` を立てて全員が知る札とする（`Step::shows_its_card`）。ほかの手順の窓に働く札は、まだない |
| エンジン `Step` | `Gain` の `card`（獲得する山） | 全員 | p.8（獲得は公開）。効果が手順を2つ以上計画する時、獲得は決定の下で待つことがある |
| エンジン `Step` | 札を名指すほかの 15 の手順の `card` | 届かない | 決定の前にこれらの手順を計画して残すカードは、準備が受け入れる札にない |
| エンジン `Pay` | 買った札 | 全員 | p.5 |
| エンジン `Playing`、`Resolved`、`NextPlay`、`ChooseWay` | `me` | 全員 | p.9 |
| 保留効果 | `player`、`when`、`count`、`frame` と `Share` | 全員。`Share` の脇に置いた札は、その束の札を見てよい人だけ | `later` のフレームは `frames!` が大きさ 0 に保つ。`Share` の記録は場の札 |

### 基本セットの外のカード

コンパイルが通る宣言を書いた。次のものは、そのカードを動かす単位が決め直す。

- Locusts の `GainCheaper::was`: 廃棄した札として `cards`（全員が知る）にした。山札の上から廃棄する時の公開を、カードを動かす時に確かめる。
- The Sun's Gift の `Arrange` と `Place` の `at`、`kept`: 見た札を戻す位置と枚数で、型 `u8` なので公開になる。見た札のうち捨てた枚数から決まるとして公開としたが、確かめていない。
- War の `Revealed` と Will-o'-Wisp の `Shown`: 公開の手順の結果を受け取る `after` のフレームで、結果は `Deliver` が運ぶ。公開の手順の `Deliver` の札は届かない欄なので、公開の時に働く札が入って、間に窓が開くようになったら決め直す。
- Ratcatcher と Royal Carriage（酒場マットの札）、手札の Reaction で自分を公開しないもの: 窓が選んだ源（`Fire` の `Source::Card`）を届かない欄にした。Ratcatcher の単位で決め直した。Ratcatcher の源は決定（廃棄する札）を尋ねるが、その時 `Fire` のフレームはもうスタックにない（`Fire` は動くとトリガーのフレームに替わる）ので、届かない欄のままでよい。窓の `used` も、手札の源が自分を公開しない時は隠す必要がある。酒場の源には印を付けず、印を付けるかを手札の中身で決めないので、`used` は手札について何も示さない（同じ単位で直した。「Ratcatcher の単位で決めたこと」）。
- `PlaySupply`、`Inherit` の札: `Step` の札として、届かない欄にした。`PlaySupply` は Band of Misfits の単位から動くが、答えのすぐ後に走って決定の時には積みにないので、届かない欄のままにした（届けば観測の検査が数える）。
- 捨てる時に働くカード（基本セットにはない）: 何枚かを一度に捨てた時の札ごとの窓は、札を名指すので隠す必要がある。今は届かない欄である。
- Possession: 操る人は、持ち主と同じく `drawn` の欄を見る（`sees_as`）。Possession の廃棄の札は `Zone::PossessedTrash` で読む（試金石の第1群の単位）。

### サンプリング: 隠した欄を埋める

- `determinize` は、隠した `drawn` の欄を最初に配る。見る側の知らない札（`unknown`）のうち、宣言した型を持つ札から1枚を、札を区別して一様に選び、持ち主の手札の隠れた枚数の1枚として手札に入れ、欄に書く。そのあと、残りの手札、捨て札、見ていない位置、山札の未知の部分を前と同じに配る。
- 「一様」の意味: 割り当ては、どの隠れた札が引いたばかりの札か、を含む。札を区別した時、引いた札が宣言の型を持つ割り当ては、どれも同じ確率になる。引いた札を先に、型を持つ札から一様に選び、残りを一様な順で配ると、そうなる。引いた札の種類 A の確率は、`unknown` のうち型を持つ札に占める A の割合で、残りの手札は残りの札からの非復元の一様な取り出し（多変量超幾何）になる。
- 止まった決定に手がない配り方: 相手の決定は、本物の対局では合法手を持つ。反応の窓は手札に Reaction がある時だけ、Bureaucrat の戻す決定は手札に勝利点カードがある時だけ尋ねる。前のサンプリングは、その札を手札から外して配ることがあった。`obscheck 3000 5 60000 20261216 1000` の `sampled_worlds` は、手のない決定で `index out of bounds: the len is 0 but the index is 0` の panic を起こして止まった。一時の出力を足して調べると、最初の 12,034 組のうち3組が手のない決定に届いた（組 5212 が Moat の窓、5324 と 9077 が Bureaucrat の戻す決定）。今の `determinize` は、止まった決定に合法手がなければ配り直す。棄却なので、残る配り方はどれも同じ確率のままである。`auto_single` が有効な時に、返った決定が2つ以上の手を持っていたことは条件にしない（下の「止まった決定が相手に教えること」）。
- テスト:
  - `a_sample_at_the_other_player_s_library_decision_round_trips_and_steps`: P0 の Library の決定で止めた小さな対局で、P1 の観測から 2,000 回 determinize し、どれも観測が元と等しく、census と区画の不変条件を守り、同じ決定を持ち、引いた札が P0 の手札にある Action で、P0 のどの手でも進められることを確かめる。
  - `determinize_deals_the_drawn_card_and_the_hand_uniformly`: 同じ対局で、引いた札の種類、手札の隠れた札、山札の未知の部分の組ごとに、上の式で確率を出す。120,000 回の determinize で `library deals: 32 allowed, 32 seen over 120000 determinizations` を出した。どの組も期待値から標準偏差の 5 倍以内にあり、許されない組は1回も出なかった（`cargo test --locked --lib determinize_deals_the_drawn -- --nocapture` を1回）。
  - `a_sample_at_the_other_player_s_reaction_window_holds_a_reaction`: P0 の Militia に P1 の Moat の窓が開いた所で、P0 の観測から 40,000 回 determinize する。どれも P1 の手札に Moat があり、窓に手がある。P1 の知らない 10 枚のうち Moat が 2 枚、手札が 5 枚なので、2 枚とも手札にある割合の期待値は 56 / 196 である。`cargo test --locked --lib -- --nocapture a_sample_at_the_other_player_s_reaction` を1回実行し、`reaction window: 11516 of 40000 samples hold both Moats, expected 11428.6 sd 90.4` を出した。
  - `the_possessor_sees_the_card_library_drew`: P0 のターンを P1 が操る時、P1 の観測は引いた札を持ち、サンプルはそれを変えない。
  - `the_marks_of_the_forced_decision_rule_are_public_and_kept_by_a_sample`: `Turn::returned` と `Turn::return_first` の4通りの組で、両方の見る側の観測がそれを持ち、サンプルが保つ。片方だけ違う2つの状態は、観測が違う。
  - `a_sample_of_another_player_s_selection_in_progress_starts_it_again`: 選んでいる途中の札は、持ち主と、そのターンを操る見る側のサンプルにだけ残る。P0 の Militia に P1 が1枚選んだ所で P0 の観測から 200 回 determinize し、どれも P1 の選択は空で、観測が元と等しく、残りの選択を進めると P1 の手札は 3 枚になる。

### 止まった決定が相手に教えること

観測は、止まった決定の種類（誰が、誰のために、どのカードの何番目の決定か）を両方に見せる（Q-0012 の仮定）。決定があること自体が、決める人の手札について何かを示すことがある。基本セットの 25 種の決定について、決める人でない見る側に分かることを書く。どれも各フレームの `allows` と `among`、集合の選択の `pick_legal`、実行のループの `Rules::auto_single` の扱い（`frame.rs`）から読んだもので、測っていない。ただし Action/1 と Bureaucrat/1 は、下の「サンプリング」のとおり、二つの世界の検査が実際に見つけた。どの決定も変えていない。

`auto_single` が無効なら、合法手が1つ以上ある決定はどれも返る。有効なら、合法手が2つ以上ある決定だけが返る（ターンの最初の決定には、前のターンが何も返さなかった時の例外 A1 がある）。`Turn::returned` と `Turn::return_first` は、どの決定が返ったかから決まるので、決定があることと同じことを示す。

| 決定 | 決定があることから分かること（無効の時） | 有効の時に加わること | 卓の相手に分かるか |
|---|---|---|---|
| Action/0 | なし（毎ターン尋ねる） | 手札に Action があり、Action が残っている | 使うまで分からない |
| Action/1（Attack への反応の窓） | 攻撃された人の手札に Reaction（Moat）がある | なし（Stop と Moat の2つ） | 公開しなければ分からない（p.13） |
| Action/1（Attack への窓の Beggar） | 攻撃された人の手札に Beggar がある | なし | 捨てなければ分からない |
| 廃棄の窓（Market Square） | 廃棄した人の手札に Market Square がある | なし | 捨てなければ分からない |
| 何枚かを一度に廃棄した時の窓（Tomb の後など） | 下にいくつの窓が待つか。Tomb の点を1枚目について取った後、Market Square を持つ人は1枚目について、持たない人は2枚目について尋ねられるので、手札に Market Square があるかが分かる | なし（2つの窓が返る時は同じ） | Reaction を使うまで、何も分からない |
| Action/1（Action の後の Coin of the Realm、Royal Carriage） | なし（酒場マットは公開） | なし | 同じ |
| Rats/1 | 手札に Rats でない札がある（なければ手札を見せるので卓でも分かる） | 2種類以上ある | 2種類以上かは分からない |
| Squire/1、Catacombs/1、Hunting Grounds/0、Squire/0、Catacombs/0 | なし（廃棄した札も Supply も公開） | なし | 同じ |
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
| Sentry/0 | なし（見た枚数は公開）。2 枚目を尋ねる時は、1 枚目の運命（廃棄、捨てる、戻す）が見える | なし（手が3つ） | 1 枚目の運命は、2 枚目の運命の後に札が動いて分かる |
| Sentry/1（戻した2枚の順） | 2枚とも戻した（卓でも分かる） | 戻した2枚の種類が違う | 種類が同じかは分からない |
| Throne Room/0 | なし（Stop がある） | 手札に Action がある | 使うまで分からない |

1つのフェイズの窓の問いは、どの出来事の窓でも同じ種類（Action/1、Start/1 など）である。観測は窓のフレームを持つので、どの出来事についての問いか（`When`）も両方に見せる。ターンの始めの窓の中で Ratcatcher が札を廃棄すると、Market Square を持つ人は廃棄について、持たない人はターンの始めについて尋ねられ、相手はこの違いを読める。二つの世界の検査の読み（`Visible::event`）もこれを読む（テスト `the_event_a_window_asks_about_is_read`）。同じ移動の窓が下にいくつ待つか（`Window::group`）も、どの決定が止まっているかの一部として、相手の決定でだけ両方に見えるものと読む。見る側自身の決定で、待つ相手の窓の数が観測に出れば漏れなので、読みはそこでは数を持たず、違いは失敗になる（テスト `the_number_of_windows_waiting_is_read_at_the_other_player_s_decision_only`）。今のカードでは、相手の窓が待つ間に見る側が尋ねられることはない。開いている窓が扱う札と、その窓で働いたランドスケープも、相手の決定でだけ読む（テスト `the_card_a_window_asks_about_is_read_at_the_other_player_s_decision`）。捨て札の窓の札は、見る側がその種類の札を捨て札に1枚も見ていなければ読まない。下に待つ窓があるかと、見ていない1枚だという印は読まない。

まとめて進める環境の単位への申し送り: 卓の相手より多くを観測が示すのは、Action/1、廃棄の窓とその下に待つ窓の数、Library/2、Bureaucrat/1、集合の選択の回数、`auto_single` が有効な時の多くの決定である。相手の決定点で観測を作らない、`auto_single` を無効にする、決める人でない見る側には決定の種類を伏せる、のどれかを選ぶ。サンプリングは、決定に合法手があること（下）だけを条件にし、`auto_single` が有効な時に返った決定が2つ以上の手を持っていたことは条件にしない。A1 で返った決定は手が1つでもよく、観測からはどちらか分からないからである。

### 二つの世界の検査

二つの世界の検査が基本セットの対局を最後まで進めるために決めたこと。

- (a) 相手の手が二つの世界で違う時（手札が違うので、Militia の相手が捨てる札、Bureaucrat の戻す札、Remodel の廃棄などで起きる）、各世界が自分の手を取る。両方の世界の合法手の組を全部試し、進めた後に見る側の読み（下）が、山札と脇の札の見た印を除いて等しくなる組から1つを選ぶ。印まで等しい組を選ぶと、隠れた選択を示す印の漏れを避けて進んでしまうからである。等しくなる組がなければ組を乱数で選び、その組を `unmatched` と数える。見る側の合法手は、二つの世界で違えば見る側に分かるので、同じでなければ失敗にする。
- (b) 選ぶ手は、いつもその決定が出す手である。Action と財宝の決定の Stop は、合法手にある時だけ選ぶ（マージした木では、Merchant の窓に Stop を選んでいた）。テスト `the_other_player_s_choice_is_one_the_decision_offers`。
- (c) 見る側の読み（`obscheck.rs`）は、観測と、手札、捨て札、Native Village マットの見た印を読まない。山札の札と、待つ効果が脇に置いた札の見た印は `visible` に入れて二つの世界で比べるが、見る側が見分けられる証拠には数えない（下の「知っていることと忘れること」）。区画を読む `visible` に加えて、各手を `State::step` と同じ実行のループで1フレームずつ進め（`step_seen`）、手順のフレームが動いた時に、その動詞と、前後の区画の枚数から、公開された札を読む。読む出来事は、公開して戻した札（Moat の公開、Bureaucrat が見せて山札に戻す札）、手札全部の公開（Bureaucrat）、山札から公開して廃棄するか捨てた札（Bandit）、山札に置いたまま見せた札（Will-o'-Wisp）と、見る側が見た札（自分の山札、または自分が操る Possession のターンの山札。相手だけが見た時は枚数）、Possession のターンの始まりに操る人が見る手札と裏向きの札（Native Village マットと脇の札。決定が無く、手の途中で過ぎるターンも）、Possession のターンに裏向きに置いた札、Island マットに置いた札、表向きに脇に置いた札（Library）、表向きに捨てた札（Vassal、Sentry、Library の脇の札）、廃棄、獲得、捨て札の一番上に出た札、何枚かを一度に捨てた枚数、シャッフル、使った札（同じ手の Clean-up が場から外す札も。見る側のログはその札を残すので、読みも持つ）、Clean-up、フェイズの決定への答え（使った札、財宝をまとめて出す、買った札、フェイズを終える）である。最後のものは、財宝をまとめて出す途中で Silver の窓が止まる時、まとめて出したことが場の札よりも先に見えるからである（Q-0014）。フレームごとの実行は、毎手 `State::step` の結果と比べ、違えば失敗にする。テスト `the_reading_of_the_steps_holds_each_public_event_of_the_base_set` は、各出来事を基本セットのカードで1つずつ起こして読む。
- 読みの比べ方: 動詞とプレイヤーと、手の終わりに札がある所（`places`）が同じ札を見せたなら、順が違っても同じ読みとする。Throne Room で2回使った Bandit が、同じ4枚を2枚ずつ逆の順で公開した組は、知ることが同じだからである。札のある所が違えば、知ることも違う。Throne Room で2回使った Sea Chart は、1回目に見せた札を2回目に引くので、同じ2枚を逆の順で見せた2つの世界では、手札にある札と山札の上の札が入れ替わる。Possession のターンに引いた札も、同じ手の中の Clean-up の前に引いたものは捨て札にあり、後に引いたものは手札にある。
- 知っていることと忘れること: 観測は履歴ではなく状態なので、手の中で見せたことは、手の終わりに札がある所でしか残らない。残し方は、誰にも見える区画にあるか、札に見た印が付いているかのどちらかである。検査は、見せた札を1枚ずつ、手の終わりにある所まで追い（`places`）、次の2つを1つの決まりとして確かめる。知っていることは、手順の見せた行いが説明できるものに限る。山札の印だけが違い、手の終わりまで残る行いで説明できなければ漏れである。見た札の束（`Loc::DeckTop`）から出た札は、出た位置を読まず、見る側がその種類の札を束の中に知っていたかだけを読む（`left_the_looked_at`）。見た札の位置は公開でないからである。ただし、山札から表向きに出た札が2つの世界で違い、一方だけにある印と同じ種類の、印の付いた札がもう一方の山札から出ていれば、その出た札が説明する（`known_card_left`）。出た札が同じ手のシャッフルで山札に入った後も、どの分かっている札が山札に残ったかは、見る側に見えていたからである（Throne Room で2回使った Lookout）。ほかにも違いがある時も、手の中で動かなかった山札の位置に違う印が付き、その位置で見せた行いがなければ漏れとする（`marked_unshown`。その山札をシャッフルした手では比べない。相手の待つ効果の脇の札も、操る人が見る行いのない手で違う印が付けば漏れとする）。War が違う札をめくった2つの世界では、めくった札の違いが、下の札に付いた余分な印を隠すからである。手札の印は、その手で捨てた札がシャッフルで山札に入った後でも、捨てたことで消えたままになる。そのため山札の印のほかが違う時は、残らない行いも説明に数える。忘れてよいことは、札のある所が残せないものに限る。残せるものが観測に無ければ、観測か印の誤りである。新しいカードは、手順の動詞がどこへ札を動かすかを `places` が知っていれば、例外を足さずにこの決まりに入る。
  - 札が動く先は、動かした行いから読む。山札に置いたまま見せた札は、位置を追い（`TAKEN`、`PUT_ON_DECK`）、引かれたら手札にある。Native Village マットに置かれたら、印と一緒にマットに残る（`TAKEN_TO_MAT`）。Possession のターンの始まりに見た脇の札は、手札に戻れば手札にある（`CAME_BACK`）。表向きに脇へ移すか、捨てるか、廃棄するか、公開して手札に加えたら、その行いが同じ札をもう一度見せるので、前の行いは比べず、後の行いだけを比べる（`TAKEN_OPENLY`、`GROUP_SHOWN_OUT`）。同じ札を同じ位置でもう一度公開した時も同じである（Throne Room で使った Seer が、残した札をまた見せる）。同じ位置に別の札が見えたら、両方を比べる。めくって脇にある札のうち、ほかの札が全部見えて出た後に1種類だけ残った札を山札の上へ戻す行いも（何枚でも）、その札をもう一度見せるものと読み、戻した位置で追う（`PUT_BACK`、`put_back_openly`。Rabble）。脇の札は表向きなので、どの札が一番上にあるかを両方が知るからである。2種類以上を戻す時は、順を持ち主だけが知るので、この行いとは読まず、公開した札を全部比べ続ける（`GROUP_GONE`）。戻した札が山札に残れば、その位置の印と比べるので、印が失われれば落ちる。めくって脇にある札は、シャッフルに入らない。1枚ずつめくる札（Sage）を Throne Room で2回使い、同じ札をどちらの使用で飛ばしたかだけが違う2つの世界は、手の終わりに同じ状態になる。Rabble を2回使い、1回目に戻した1枚と2回目に新しくめくれた1枚が入れ替わっただけの2つの世界も、同じ札を見て同じ状態に終わり、どちらの札を2度見たかだけが違うので、忘れた組として終える。
  - 残せない所（`Place::Nowhere`）は、上の「後の行いだけを比べる」場合のほかに3つある。シャッフルで山札に入った札（捨て札の印はシャッフルで消え、観測は「山札のどこかにある」を持たない）、ターンの使用の数だけが覚えていた使用（Supply の札や脇の札を置いたまま使ったもの。次のターンの始まりで数が空になる）、捨て札の一番上に見えた後で捨て札から出たかもしれない札である。手札と場の札は、そのプレイヤーの Clean-up で捨て札に移り、その後の同じプレイヤーのシャッフルで山札に入る。Clean-up の前のシャッフルでは、場の札と手札は山札に入らない。
  - 捨て札の一番上は、その種類の札が1枚あることだけを示す。上に別の札が載った後は、捨て札の印がその種類を1枚以上持っていれば、観測は見せたことを全部持っている（`held`）。印は下限なので、前からあった1枚か新しい1枚かは区別しない。印が持っていなければ忘れてよいことにはせず、落とす。シャッフルも、したことは山札と捨て札の枚数（`visible`）と、消えた印にしか残らないので、`held` に入れる。
  - 読みがそのままでは違う時は、同じプレイヤーが表向きに捨てた札と、2枚以上をまとめて捨てた時に一番上に見えた札を、その捨て札の札として1つに合わせてもう一度比べる（`in_one_pile`）。合わせるのは、その全部がまだその捨て札にあり、捨て札の印が枚数まで全部を持つ時だけである。Sir Michael の相手が手札から捨てた2枚の一番上と、続けて山札から見せて捨てた札が入れ替わった2つの世界は、捨て札も印も一番上も同じになり、どちらがどこから来たかは公開のログだけが持つ。持ち主だけが知る札が見えた時と、違う札に印が付いた時は、印が足りないので落ちる（テスト `a_top_of_several_and_a_card_shown_that_change_places_are_one_pile`）。
  - 手札にある札は、どの動詞で見せたかを状態が持たない。Possession のターンに Will-o'-Wisp が1枚引き、次の1枚を公開して手札に加えた時、同じ2枚が逆の順で来た2つの世界は、手の終わりに同じ手札と同じ印になる。検査は、見せて手札にある札を1つにまとめて比べ（`in_one_hand`）、札の種類と枚数が同じなら忘れてよいとする。ログは履歴なので動詞の違いを残す。そのためこの組は同じ読みとはせず、忘れた組として終える。
  - 手札の全部を見せる行いは、その時の手札を全部言い直すので、同じ手の中でそれより前に見せた手札の札に取って代わる。後から来た札だけを足す。1回目に見せて2回目に無い札は、手札から出た行いが見せた所にある。表向きに捨てた札は捨て札にあり、その行い（`discard face up`）を捨て札の印と比べるので、印が失われれば落ちる。その札は、手札にある札からは引く（`LEFT_HAND`）。Throne Room で2回使った Royal Blacksmith が、同じ枚数の Copper を違う分け方で捨てた2つの世界は、手の終わりに同じ状態になる。見せずに手札から出た札は、印も種類を持たない（下限が下がるだけである）ので、2回目に見せた時に忘れてよい。
  - Famine が公開して山札に混ぜて戻した札も `Nowhere` に当たる。公開した枚数、戻した枚数、捨てた Action の札は比べ続ける（`forgotten_by_famine`。この決まりだけで許した組は別に数えて出す）。札を使うフェイズの答えは、同じ手の中で同じプレイヤーの捨て札のシャッフルが後に続く時に落とす（下の「観測の場の記録」）。
  - 山札に置いたまま全員に見せてよい札の枚数は、カードごとにルールから書いた表 `REVEALS_IN_PLACE` が決める。手順がそれより多く見せても、読みは数えない。見るだけのカードが公開の手順を使う誤りは、印もログも観測もそろって札を見せるので、カードのファイルの外に書いた表がなければ見分けられない。山札に置いたまま見せるカードを足す時は、この表に1行足す。足し忘れると検査が落ちる。捨て札の全部を見せる手順は、`may_show` が同じようにルールから決める（Bad Omens が山札に置いた Copper が2枚に満たない時だけ）。手札を公開する札（Bureaucrat、Cutpurse、Fear、Moat、City Quarter、Royal Blacksmith、Legionary）には表がない。ルールより多く手札を公開する誤りは、この検査では見つからない。
  - 人なら覚えていられて状態が持たないものは、上の `Nowhere` の札（山札のどこかにあると知っている札）と、同じ種類の札が捨て札に2枚あると分かる場合（一番上の札と前から知っていた札が別の札だと分かる時）である。
- 判定の順（`read_apart`、`obscheck.rs`）: 観測が違い、山札と脇の札の印のほかにも `visible` か読みに違いがあり、その印に説明のないもの（`marked_unshown`）がなければ通る。違いがその印だけか、説明のない印があれば `the marks of a deck or of the set-aside cards tell the worlds apart, and no act of the step showed the viewer why` で落ちる。観測が等しく、`visible` が等しく、読みの違いが、そのままか `in_one_pile` で合わせた後に、`forgotten` の落とす項目だけなら通る（`forgotten` と数える）。そのほかで、二つの状態が等しければ `the reads of the step differ on equal states` で落ち、状態が違えば `the viewer can tell, the observations agree` で落ちる。前者は、読みが状態の持たないものを読んでいるか、エンジンが手の途中で見せたものを記録していないか、どちらも起こりうるので、組を読んでから直す側を決める。後者は、漏れか、観測が写していないものがあることを指す。縮めたテストも `step_both` と同じ `read_apart` を使う。
- 相手の手札を共有する組（`hand_worlds`）: 二つの世界の相手の手札が違うと、相手が札を使う手は、両方の手札に同じ札がある時しか比べられない。`hand_worlds` は、対局を進めて相手が札を使える Action の決定で止め、見る側の観測を determinize した状態と、その相手の手札以外の隠れた札（捨て札の隠れた札、見る側の見ていない位置、山札の未知の部分）を配り直した状態を組にする。2つの観測が元と等しいことを確かめてから、同じ検査で進める。テスト `two_worlds_sharing_the_other_player_s_hand_observe_the_same_until_told_apart`。
- 失敗の報告: 観測が違うのに読みが等しい手は、決定の種類、直前の手、観測の違った所（スタックなら違った2つのフレーム）を挙げて落ちる。例: 下の植えた誤り 1 の出力。
- 検査の道具: 実行のループが呼ぶ確認（往復、サンプルの始めの観測、サンプルの対局、ログの再生、抜いたログの再生）を差し替えられるようにし、どれかが失敗するとその名前で数えられ、panic も数えられることを確かめた（`run_reports_each_check_that_fails`）。例の終了の判定を `Report::failed` にし、その各項と `TwoWorlds::clean` の各項を確かめた（`the_verdicts_read_each_term`）。古い二つの世界のテストは、二つの世界が違って始まり、見分けられた組があることを確かめる。サンプルは平均 40 手以上進めてから取ることを確かめる（`depth`）。公開の数は1つずつ名前で比べる（`each_public_counter_is_named_when_it_alone_differs`）。札の数の恒等式は、1枚多いか少ない札と、1つ多い隠れた場所で落ちる（`the_identity_check_fails_on_one_card_or_place_off`）。
- 限界: 読みが持つのは、基本セットのカードが使う公開の動詞と、`RevealInPlace`、`TopToHand`、`ShownToHand`、`RevealDiscard`、`DiscardToDeckShown` である（後の5つは書いたが、基本セットのカードでは起きない）。組は最初の違いで止まる。自分の山札を1枚多く見る誤りは、2つの世界で見る側の引く札が同じなので見つからない。Haunting で戻す札を手順が見せる誤りもここでは見つからず、`selfcheck` が捕まえる。自分の手を取る時の先読みは1手で、集合の選択の途中の手が後で合わなくなることがある（`unmatched`）。`hand_worlds` は相手の手札の漏れを試さない（手札が同じなので）。相手のカードごとの使用は、エージェントが買う札に左右される。手札や捨て札を公開する手順を、公開してはならないカードが使う誤りは、`REVEALS_IN_PLACE` に当たる表がないので、単体のテストだけが捕まえる。

### 観測とサンプリングに残る項目

- 見る側自身の決定で `determinize` の合法手の確認を省く（上の約 110 ns の大部分）。
- `WorldChance` が相手の捨て札に見せる一番上を、最も小さい種類のままにせず変える（レビュー役の植えた誤り U2 は、4 つの単体テストだけが捕まえる）。
- 届かない欄に届いた時、release の呼び出し側にそれが見えるようにする（`Observation::unreached` は今 `pub(crate)`。サンプルはその札を写す）。
- `drawn` の宣言は、見る側がその札を見ていないことを前提とする。基本セットの外のカードが、山札の上に Action を置き、見る側がその位置を見ると、観測は欄を隠し、`determinize` は別の Action を配るか、手札の隠れた札がなければ panic する。レビュー役がコードから読んだもので、動かしていない。
- 相手の Library の脇に置く道は、二つの世界の検査でほとんど動かない（レビュー役の計数）。相手の山札の一番上を共有する組が要る。
- まとめて進める環境の単位は、決定の存在の表から、観測を作る決定点を選ぶ。どれを選んでも、見てよいログに同じ規則が要る。

## 試金石の第1群（Duration、追加ターン、Possession）の単位

Caravan、Outpost、Possession と、Possession が要る Potion を動かした。場に残る札、同じ札の2回の使用、追加ターン、他のプレイヤーが決めるターンの、最初の4枚である。カードごとの裁定は [docs/rules/cards/seaside.md](../rules/cards/seaside.md) と [docs/rules/cards/alchemy.md](../rules/cards/alchemy.md)、ターンの手順は [docs/rules/turn-structure.md](../rules/turn-structure.md) にある。数はどれも、書き添えたコマンドの1回の実行の出力である。

### 動かしたもの

- 準備: `RUNS` に Caravan、Outpost、Possession、Potion の4行を足した。王国カードのコストに Potion があれば、基本の山の後、王国の山の前に Potion の山（16 枚）を置く（Dominion-Alchemy-Rules の PDF 2 ページ目）。そうでない王国の種類の並びは前と同じである。ほかの基本セットの外のカードは、前と同じく名指しして拒む（テスト `setup_refuses_every_card_the_loop_does_not_run_by_name`）。
- Duration: 後の効果を登録した札は保留効果のホストになり、Clean-up で残る。Throne Room は使った札の `keeps` に入り、ホストを直接使った札だけがホストと一緒に残る（ホストを使った札を使った札は残らない。下の「場に残る札と私的に見る手順の決め事」）。同じ値の後の効果は1項目にまとまり、数を持つ。ターンの始めの窓は、そのターンのプレイヤーの項目だけを出し、1回分ずつ解決する。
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
| P1 がそのターンに引く札 | 見る（引く移動の見た印が P0 にも付く） | 手札にあれば手札の印、捨てれば捨て札の印（シャッフルまで） | 自分の札 | p.5 | ルールブック |
| P1 が効果で見る札（Sentry の山札の上） | 見る | 両方が見た山札の位置として残る | 自分の札 | p.5（効果で見てよい札も見る） | ルールブック |
| Library が引いて尋ねる札（フレームの札） | 見る（`sees_as`） | 手札の印 | 自分の札 | p.5、Dominion2nd p.13 | ルールブック |
| P1 の捨て札（Harbinger で調べた時） | その時点の全部を見る | 捨て札の印（シャッフルまで） | 自分の札 | p.5、Dominion2nd p.12 | ルールブック |
| P1 の捨て札（効果で調べない時） | 前からある札は一番上と印の札だけ。そのターンに置かれた札は見る | 同じ | 自分の札 | Dominion2nd p.9（捨て札は調べない） | Q-0010 |
| P1 だけが前のターンまでに見た山札の位置 | 見ない（引けば見る） | 同じ | 自分の札 | なし | Q-0010 |
| Clean-up で引いた P1 の次の手札 | 見る | 手札の全部に印。P1 の次の Clean-up で捨て札の印に移り、シャッフルで消える | 自分の札 | p.3 の例、p.5 | ルールブック |
| 脇に置いた P1 の廃棄の札 | 見る（公開） | 公開 | 見る（公開） | p.5 | ルールブック |
| P1 の決定（誰が、誰のために、何の決定か） | 自分が答え、合法手を持つ | なし | 決定の種類だけ見る。合法手は持たない | Q-0012 | 仮定（Q-0012） |
| P0 自身の手札、山札、捨て札 | 自分の札 | 自分の札 | 見た印の分だけ | Dominion2nd p.9 | ルールブック |

表の各行には、観測がその事実を持つことか持たないことを確かめるテストがある。`the_possessor_sees_the_possessed_hand_and_holds_the_choices`、`sentry_in_a_possessed_turn_shows_the_possessor_the_cards_and_sets_the_trashed_one_aside`、`library_in_a_possessed_turn_shows_the_possessor_the_drawn_card`、`the_possessor_sees_the_discard_pile_harbinger_looks_through`、`the_possessor_sees_the_next_hand_drawn_in_the_clean_up`、`trashed_cards_are_set_aside_and_return_after_the_clean_up`（`engine/src/cards/alchemy/possession.rs`）、`determinize_in_a_possessed_turn_deals_every_consistent_assignment_uniformly`（`engine/src/observe.rs`）である。

### 誰が答えるか

公開の読み取りは `State::decision()`（と `State::status()`）の `Decision::actor` で、Possession のターンには操る人を返す。`subject` はルールの上で誰の決定かを言う。2つのエージェントで対局する呼び出し側は、`actor` を聞き、`observe(actor)` を渡せばよい。テスト `a_caller_asks_the_possessor_and_its_observation_holds_what_it_may_know` は、Possession のターンを公開の API だけで進め、どの決定でも、`actor` が操る人で、その観測の合法手が本物と等しく、観測が P1 の手札の全部を持つことを確かめる。`engine/examples/caller.rs` は、もともと `actor` を読む。

### 観測とサンプリング

- フレームの欄: 4枚のカードの止まる構造体のうち欄を持つものはない（Caravan の `NextTurn` は大きさ 0 の後の効果、Outpost、Possession、Potion は止まらない）。エンジンに足したのは `Step::LookDiscard { player }` だけで、欄はプレイヤーなので公開と宣言した。届かない（`unreached`）と宣言した欄で、この単位で届くようになったものはない。観測の検査は、往復ごとと二つの世界の手ごとに、`unreached` が 0 でなければ落ちる。下の実行では `failures=0` だった。
- 届かない欄の見え方: 読み取り `Observation::unreached` を公開にした。`observe` の中の assert にしなかった。準備がそうした欄に届くカードを拒む限り、0 でない値はエンジンの誤りであり、そのとき呼び出し側（まとめて進める環境）は、学習の途中で panic するより、その観測を捨てるか数える方を選べる。検査とテストは、そうした欄を手で置いた状態で数え方を確かめる（`a_frame_field_declared_unreached_is_counted_and_fails_the_round_trip`）ので、assert にするとその確かめ方を変える必要がある。
- `drawn` の宣言: 前は、見る側がその札を見ていないことを前提にしていた。見る側が持ち主のターンを操る時は、前から見せていた（`sees_as`）。見る側がその札の山札の位置を見ていた時（Possession のターンに Artisan で山札に置かれた Action を、Clean-up の後も山札に残っていれば、後で持ち主の Library が引く時）、観測は欄を隠し、`determinize` は別の Action を配るか、手札に隠れた札がなければ panic した。テスト `a_drawn_card_whose_deck_position_the_viewer_saw_is_kept` は、P1 が公開して山札に置いた Village を P1 の Library が引く対局で、直す前に `the drawn card's types match no hidden card of its owner` で panic した。今は区画が最後に引いた札を誰が見たかを持ち（`Own::drawn_seen`。引く移動の時の、その札の見た印）、観測とサンプルはその見る側に欄を見せたまま残す。誰がどの山札の位置を見たかは公開なので、この印も公開である。観測がこの印を持つのは、フレームがその札を持つ間だけである（`observe.rs` の `mask_frames`）。その後は、手札のどの札を最後に引いたかは過去の出来事で、見る側が手札について知ることは手札の印が持つ。印を残すと、Throne Room で使った Reckless の Sea Chart の後、手札の印まで等しい二つの世界で観測が違った（`obscheck 0 0 3000 5150 1000 47` の 1141 組目、テスト `who_saw_the_card_drawn_last_is_history_once_no_frame_holds_it`）。
- 一様さ: `small_game` を P0 が操る P1 のターンにした状態で、P1 の手札は見え、隠れた場所は P1 の捨て札の一番上の下、P0 の見ていない P1 の山札の位置と未知の部分、P0 の自分の固定された位置である。本物の状態から候補を全部作り、P0 の観測が等しいものを集め、隠れた札の並べ方の割合で確率を出した。それが観測から導いた一覧と等しく、120,000 回の `determinize` で、どの配り方も期待値から標準偏差の 5 倍以内にあり、ほかの配り方は出なかった（`cargo test --locked --lib determinize_in_a_possessed -- --nocapture` が `possessed deals: 8 allowed, 8 seen over 120000 determinizations` と表示した）。サンプルの合法手は本物と等しい。Library の引いた札の一様さのテストは、持ち主と見る側を入れ替えたものを足した（第4回のレビューの U1）。
- 二つの世界: 観測の検査の王国の3つに1つは Possession を持つ。Possession のターンでは操る人が P1 の手札と引いた札を見るので、`two_worlds` の組のうち、P1 の手札が違う組は、そのターンが始まった所で見分けられ、観測も違う（`told_apart_possessed_as_possessor`）。乱数のエージェントは Possession を遅くにしか買わないので、`possessed_worlds` を足した。欲張りなエージェントで Possession のターンまで進め、組の半分はそのターンの最初の決定で（操る人に見えない札だけが違う）、残りはその前の最後の決定で（P1 の手札も違う）、見る側の観測から2つの世界を引き、見る側は組の半分で操る人、半分で操られた人である。数は下の「確かめたこと」にある。検査の読み（`visible`、`shown_by`）は、操る人が見る P1 の手札と選んでいる途中の札、P1 が引いた札、P1 が調べた捨て札を読む。

### ログ

`GameLog` は、Possession のターンの選択を、その actor（操る人）と一緒に記録する。追加ターンは状態だけで決まるので、記録するものはない。全部の偶然の結果を持つログは、別のシードで再生しても同じ最後の状態になる（テスト `games_with_extra_turns_and_possessed_turns_replay_without_the_seed`、Possession と Outpost のある王国の 60 局。`cargo test --locked --lib games_with_extra -- --nocapture` が `replayed turns: outpost=188 possessed=33 possessor_choices=199` と表示した）。ログは前の単位と同じく対局の完全な記録で、プレイヤーには渡さない。

### 決定を返す決まり（A1）と追加ターン

「決定を1つも返さなかったターン」は、種類を問わず直前のターンである。Outpost のターンと Possession のターンも1つのターンで、Possession のターンでは操る人に返した決定がそのターンに返した決定である。返す最初の決定は、そのターンの actor が受け取る。どのターンにも Action フェイズの決定があるので、`step` は2ターン以内に戻る。コードは変えていない（`Turn::returned` と `Turn::return_first` は種類を問わずターンごとに動く）。テスト `a_turn_after_a_possessed_turn_that_returned_nothing_returns_its_first_decision` は、札のない P1 の Possession のターンが何も返さず、P1 の普通のターンの最初の決定（手は Stop だけ）が P1 に返ることを、`a_possessed_turn_after_a_turn_that_returned_nothing_returns_its_first_decision_to_the_possessor` は、何も返さなかった P0 の Outpost のターンの後、P1 の Possession のターンの最初の決定（手は Stop だけ）が操る人 P0 に返ることを、`a_turn_after_an_outpost_turn_that_returned_nothing_returns_its_first_decision` は Outpost のターンの後の P1 のターンで同じことを確かめる。前の版の1つ目のテストは P1 を2回続けて操っていたが、2023 年のエラッタの回で、その対局は規則で起きなくなったので、今の形に変えた。

### 上限

- フレームの積み: 使用の外の深い所に、ターンの始めの窓が保留効果を解決する所（Action の決定、`SetPhase`、窓、効果のフレーム）を足した。`RUNS` の新しい列 `starts` が効果のフレームの数で、Caravan は 2（引く手順と、シャッフルの窓ともう一度の引く手順）である。3 + 2 = 5 は、どの王国にもある財宝の使用の 5 と等しいので、上限を決めない。
- 保留効果: Caravan の `later` が1つ加わる。場に残すだけの項目は、どのカードが登録しても同じ値なので、プレイヤーごとに1項目で、`RUNS` の `holds`（Outpost）のある王国ではプレイヤーの数を足す。
- 固定される場の記録: 種類ごとの `pins` と山の枚数の積の和に、使用中の1枚の 1 を足す式に決め直した（容量の表の場の記録の行に導き方）。Throne Room は 2、Vassal は 1、Caravan と Outpost は 1。この式で、Throne Room、Vassal、Caravan、Outpost のある王国は 51 である。
- `RUNS` の各値が上限を決めるか: テスト `each_runs_value_sets_a_bound_or_is_slack` は、表の写しで1つの値を1つ下げ、その行のカードだけの王国（基本のカードは基本の山だけ、Potion は Possession の王国、Cursed Gold は Pooka の王国、Will-o'-Wisp と Boon は Druid の王国、Hex と State は Werewolf の王国。廃棄する札には Tomb を足す）で3つの上限が変わるかを見る。積みの上限は種類ごとの項の最大と札を使う種類の段の和で、種類を足すと競う項が増え、王国全体の `fires` と `starts` が上がって窓の項も上がるだけなので、自分のカードだけの王国で上限を決めない値は、どの王国でも決めない。保留効果と固定の上限は和なので、その列はカードのある王国でいつも決める。`cargo test --locked --lib each_runs_value -- --nocapture` が出した、上限を決める値と王国は次のとおりである。
  - 積み: Sentinel の `cont` 3 と `trashes` 2（{Sentinel} で 7）、Modify の `cont` 3 と `trashes` 1（{Modify} で 6）、Bandit の `cont` 4 と `trashes` 1、Chapel の `cont` 1 と `trashes` 4（{Bandit} か {Chapel} と Tomb で 7）、Transmute と Treasure Map の `cont` 4 と `trashes` 1（7）、Council Room、Festival、Outpost、Ratcatcher、Bazaar、Warehouse、Familiar、Haven の `plan` 3（6）、Famine の `plan` 3（{Werewolf} で 7）、Astrolabe、Philosopher's Stone の `plan` 2（6）、Cursed Gold の `plan` 2（{Pooka} で 6）、Harbinger、Market、Poacher、Lookout の `plan` 4（7）、Sentry、Sea Chart、Will-o'-Wisp の `plan` 5（8）、Wharf、Sea Witch の `starts` 3（6）、Tactician の `starts` 4（7）、Merchant の `fires` 1（6）、Moat の `fires` 2（7）、Beggar の `fires` 3（8）、Vassal の `plan` 3 と Royal Carriage の `fires` 1（16）、Band of Misfits、Overlord の `in_place`（25）。廃棄で働く `on_trash` は、Chapel のある王国で、Tomb、Squire、Catacombs の 1（7）、Rats の 2（8）、Hunting Grounds の 3（9）。獲得で働く `on_gain` は、Port の 1（6）、Lost City の 2（7）。
  - 保留効果: Outpost の `holds`（{Outpost} で 2）。
  - 固定: Band of Misfits、Caravan、Outpost、Overlord、Royal Carriage、Throne Room、Vassal、Fishing Village、Merchant Ship、Wharf、Sea Witch、Astrolabe、Tactician、Tide Pools、Haven の `pins` 1（11）。
  - 残りの値は、どの王国でも上限を決めない。多くは、どの王国にもある財宝の使用の 5、または自分の使用の窓の項より小さい。Militia と Throne Room の `cont` 1、Caravan の `starts` 2、Library の `cont` 3、Potion と Possession の `plan` 1 もここに入る。テストは、この値の名前の一覧を固定している。
- 決定から使う Action が場の記録を見つけられない道: 準備は固定の上限が `IN_PLAY_CAP`（256）を超える王国を拒むので、256 の記録が全部生きていても、固定された記録は入る札を除いて 255 以下で、どれかを数に落とせる。届かないことを、上限の式と、256 の記録が全部生きている対局で Village が場に出るテスト（`an_action_played_from_the_decision_always_finds_an_in_play_record`）で示した。コードは変えていない。

### 決めたこと

- 働いた Outpost は追加ターンの Clean-up まで残る（Seaside2nd の PDF 3 ページ目の Duration の決まりの読み、Q-0016）。
- Possession の脇の廃棄の札は、種類の番号の順に捨て札に戻し、最後の札が一番上になる（Q-0015）。
- Possession のターンに操る人が知るものは、上の表の Q-0010 の行のとおり仮定 A のまま（2026-12-16 にユーザーが A と答えた）。Harbinger の捨て札を調べることは、カードの効果で見てよい札として操る人に見せる（Dominion-Alchemy-Rules の PDF 5 ページ目）。
- Throne Room が使った Throne Room が Duration を使うと、Duration を直接使った内側の Throne Room だけが残り、外側の Throne Room は使ったターンの Clean-up で捨てる（Seaside2nd の PDF 3 ページ目、ユーザーが提供した 2019 年の規則の変更を集めたページ）。この回は2枚とも残すと推論していたが、PR 21 のレビュー B の指摘で直した。
- 観測の検査は Possession を3つに1つの王国に入れる。自己検査の王国は、引く集まりから一様に選ぶまま変えない。

## Possession と Outpost の 2023 年のエラッタの回

Possession と Outpost は、2023 年のエラッタに合わせた規則で動く。

### wiki のページが変えたもの

- 1ターンに何回使っても、Possession のターンは1つ。`ThisTurn::possessed` を数から真偽にした。テスト `two_possessions_in_one_turn_give_one_possessed_turn`、`throne_room_on_possession_gives_one_possessed_turn`。
- 操られた人の2回続けての追加ターンになる Possession のターンは行わない。`ExtraTurns::take` が、直前のターンが同じ人の追加ターンなら先頭の Possession のターンを外して次に進む。外した数は自己検査の `extra_turns` の行の `possessed_not_taken` に出る。テスト `a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken`。「続けて」をターンが行われる順で数える読み（間に相手のターンがあれば切れる）は Q-0017 にし、テスト `a_possessed_turn_after_the_other_player_s_turn_is_taken_after_an_outpost_turn`、`possessed_turns_of_the_two_players_may_follow_each_other` で固定した。この制限があれば、同じターンに得た2つ目の Possession のターンは1つ目の直後に来て必ず外れる。列に容量がなければ、1ターンに1つの決まりと、回数を足して制限で外す決まりは同じ対局になる（レビュー A の型で、列を 16 にした時に違いが 0）。エンジンの列は 4 項目なので、回数を足す決まりでは、外れる Possession のターンが列を埋め、行えるターンを落とすことがある（下の植えと、PR 21 のレビューの後で直したこと）。
- 勝利点トークンは操られた人に残る。Debt だけが操る人に行く（ルールブックの PDF 5 ページ目も同じことを書く）。`Counter::VpTokens` は受け取る人に入れる。Debt は操る人に行く（「Overlord と Debt の単位」）。テスト `victory_tokens_of_a_possessed_turn_stay_with_the_possessed_player`、`victory_tokens_got_in_a_possessed_turn_count_for_the_possessed_player_at_the_end`。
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

Q-0011 のユーザーの答え（2026-12-17）は、今のエンジンのままでよい、である。待っている追加ターンは、2つのページの決まりで行う。決まりは、直前のターンのプレイヤーの追加ターンから行い、1人に複数あればその人が選ぶ、である。エラッタのページのコメント欄の例（同じ人に Possession のターンと Outpost のターンが待つ）も、制限を取る時にターンの順で数え、選ぶ順で行えるターンが変わるとしていて、エンジンの読み（Q-0017 の選択肢 A を含む）と合う。

- 型: 2人、各ターンに Outpost を 0 回から 2 回、Possession を使うか使わないか。エンジンの `ExtraTurns`（直前のターンのプレイヤーの項目を予約された順に取る）と、ページの決まり（そのプレイヤーの選び方を全部たどり、Outpost は使った回数だけ予約する）を同じ手で並べて進め、たどり着く組を幅優先で全部たどる（組は有限）。各組で、ページの決まりの各選び方が取るターンと、エンジンが取るターンを比べた。`cd engine && cargo test --locked --lib the_queue_takes -- --nocapture` が `extra turn model: joint_points=331 page_choices=347 outpost_not_taken=136 possessed_not_taken=24 longest_queue=3` と表示した。どの組のどの選び方でも等しかった。選び方が2つ以上ある組はあるが、行えないターンを先に外すか後で外すかの違いになる。列の最長は 3 項目で、容量の 4 に届かない。
- 全部を予約された順に行う決まりとは違う。最小の例は、P0 が Outpost と Possession を使い、Outpost のターンでもう一度 Outpost を使った後である。ページの決まりでは P0 の2つ目の Outpost のターンが先に来て3回続けてのターンとして外れ、P1 の Possession のターン、P1 の普通のターンと続く。予約された順では P1 の Possession のターンの後に P0 の Outpost のターンを行う。テスト `an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`（`cards/alchemy/possession.rs`）がエンジンの順を固定する。2つの決まりが分かれる場合の数は測っていない。
- エンジンはページの決まりを実装している（`ExtraTurns::take`）。1ターンに得た追加ターンは、ターンが終わった時に、Outpost のターン、Possession のターンの順で列の最後に入る。

### 同点の判定

Dominion2nd の PDF 6 ページ目は、同点ならターンの少ない方が勝つと書き、追加ターンには触れない。Seaside2nd の PDF 5 ページ目（Outpost の項）と Dominion-Alchemy-Rules の PDF 6 ページ目は、追加ターンを数えないと書く。wiki のページのコメント欄の回答も、追加ターンは経過したターンの数に入らないとする。エンジンは前から通常のターンだけを数える（テスト `the_possessed_turn_does_not_count_for_the_tie_breaker`）。

## 場に残る札と私的に見る手順の決め事

### 場に残る札

- 規則: Duration を直接使った札だけが、その Duration と一緒に残る（Seaside2nd の PDF 3 ページ目、ユーザーが提供した 2019 年の規則の変更を集めたページの、場に出さずに使った持続カードの節。[cards/seaside.md](../rules/cards/seaside.md) の共通の決まり）。前の `Zones::staying` は `keeps` を不動点までたどったので、Throne Room が使った Throne Room が Duration を使うと、外側の Throne Room も残った。
- 表し方: `keeps` は「この札を直接使った札」のままにし、Clean-up はホストから1段だけたどる（ホストと、ホストの `keeps`）。2025 年 2 月のエラッタのページの表では、Band of Misfits、Overlord、Inheritance、Way of the Mouse が選べるのは持続でないカードだけで、Necromancer と Captain は前から持続でないカードだけを使う。ここまでに読んだページでは、場に出さずに持続カードを使う札は今はなく、保留効果のホストはいつもその持続カード自身である。そのため、1段の決まりに印は要らず、保留効果の項目はそのままでよい（ページから読んだことで、29 枚の外の札は作っていない）。2025 年のルール（持続カードか、それを再使用した札がターンの終わりに場にないと、その分の使用時効果を失う）は作っていない（「ルールの仮定の表」の下の、カードの単位で決める細部の段落に書いた）。
### 私的に見る手順を私的なまま固定する

観測の検査は、エンジンが手順に付けた見え方を読んで比べるので、私的な手順を公開の手順で書いたフックは、どの検査も通る（レビュー A の植え R22 は 356 のテストと2つの検査を通った）。テストの道具 `selfcheck::kit` に、2つの世界の検査を足した。`worlds` は、見る側が見ていない2つの場所の札を入れ替えた2つの対局を作り、`alike` は同じ手で両方を進め、`after` より後のターンの、見る側の最初の決定まで、決定ごとに見る側の観測を比べる。`drawing` は、引く札と手札の札を入れ替えた世界を作る（引いた後は2つの世界の手札が同じなので、引く手順だけが世界を見分けさせうる）。

何枚かを一度に捨てる手順と、同じ札を山札に置く手順は、同じ手なら2つの世界で同じ札が動くので、2つの世界の検査では見分けられない。この2つは、他の見る側が知る札を直接確かめるテストで固定した（Poacher には `poacher_shows_the_number_discarded_and_the_top_card_only` を足した）。
## 二つの世界の検査の読み（Throne Room で2回使った Bandit）

この節は、`engine/src/obscheck.rs` の読みが何を見て何を見ないかを書く。

`step_seen` は、フレームが表向きに捨てた札が一番上に出た時、その一番上を読まない。捨て札に向かう札の読みは、シャッフルの前と後で分ける。表向きの捨ての札は、`discard face up` として読み続ける。何枚かを一度に捨てた時（`discard together`）、Clean-up、札が捨て札を離れた後の一番上は、ほかで見えない札を見せるので、前のとおり読む。獲得の後の一番上も、獲得した1枚なので分け方に左右されず、変えていない。


### 検査がまだ読まないこと

二つの世界の検査が示すのは、動かした組で失敗が出なかったことだけで、漏れがないことの証明ではない。いまの読みについて分かっている穴は次のとおりである。

- 同じ手の後のフレームが覆う一番上: 表向きに捨てた札の中から選んだ一番上は読まない。後のフレームが覆うと状態にも残らないので、その選び方の誤り（P17）は、どの二つの世界の検査にも見えない。手の終わりまで残った一番上は `visible` が読むが、エンジンが見せた札を観測が写すので、選び方の誤りはそこでも見えない。守るのは区画のテストだけである。そのテストが全部の世界で同じに保つものに依る選び方は、そのテストにも見えない。同じに保つのは、各場所の枚数、二つの捨て札の公開の一番上と見た印、手札の見た印（どの世界も印はない）、両方が見た山札の位置と、種類は決まったが誰も見ていない山札の位置と、持ち主でない方だけが見た山札の位置（どの世界にもない）、脇の群、場、Supply、廃棄置き場の中身、山札の中での位置の並び（誰も見ていない位置が下、持ち主だけが見た位置が上）、各世界で同じシードの `Chance`、動かすのが持ち主自身であること（操られたターンの動きはない）である。変えるのは一度に1か所なので、2か所の組み合わせにだけ依る選び方も見えない。
- シャッフルで分ける読み: 分けるのは捨て札に向かう札（`discard face up`、捨て札の一番上、`discard together`）の読みだけである。獲得（`gain`）の読みは分けない。ただし、捨て札への獲得の後の一番上は読み、それはシャッフルで分ける。
- 二つの世界で同じ選択肢が出る相手の選択: 検査は両方の世界で同じ答えを取るので、その答えが漏れても見えない。Sentry で戻す2枚の順がこれで、守るのは単体テスト（`the_other_player_cannot_tell_whether_sentry_changed_the_order`）である。
- Sentry の1つ目の答え: 2つ目を選ぶ間、相手の観測は、`FateOf` の `first` から、札が動く前に1つ目の答えを読める。Sentry が終わると、観測には何も残らない。
- `throne_worlds` の届かない所: 相手の手札を二つの世界で同じに保ち、Vassal を通した Throne Room を作らず、操られたターンには偶然でしか入らない。手札が違う時にだけ見える誤りは `two_worlds` などに任されるが、そこでは Throne Room で Bandit を使う形がまれである。
- 1,000 組の `two_worlds` が見つけられない形: CI は `two_worlds` を 1,000 組動かす（`ci/checks/32-engine-games.sh`）。60,000 組に1組しか現れない形は、1,000 組では見つからない。1,000 組のままシードを足しても見つける力はほとんど増えず、見つけるには組の数を増やす。60,000 組を動かす時間は、ここでは測っていない。
- プレイヤーごとのログ: 途中の一番上は順なしで持ち（`Entry::Covered`）、二つの世界の検査は 1 手ごとに等しさを比べる。手をまたぐ公開の順は比べない。この検査の読みは観測（いまの状態について知ること）に合わせたもので、ログを方策に渡す時は、順まで比べる別の比べ方が要る。

### Python

行と合法手の印（mask）は変わらない。Python の `Game.observe` は `state.observe(viewer)` を `encode::encode` で行にし、mask はその観測の `legal()` から作る（`python/rust/lib.rs` の `observe`）。どちらも観測だけの関数で、縮めた対局の二つの世界は同じ状態に行き着く（`assert_eq!(a, b)` が通る）。直しが触るのは `engine/src/obscheck.rs` と `engine/examples/obscheck.rs` と、`engine/src/zones.rs` のテストのモジュールだけで（`git diff --name-only origin/main...HEAD`）、行と mask を作るコードには入らない。そのため Python のテストは足していない。`uv run --locked pytest -q -rs` は `95 passed` を出した（5e86e02 での1回と、頭の `ci/run.sh` の中）。

### CI

- 勧め: CI の大きさとシードは変えない。この形は、届くようにした検査と単体テストが CI で毎回通る。60,000 組の実行は、観測、区画、検査（`observe.rs`、`zones.rs`、`obscheck.rs`）を変える単位が、着地の前に、いくつかのシードで手元で動かす。
## Ratcatcher の単位（酒場マットの札を呼ぶこと）


### Ratcatcher の単位で決めたこと

- 呼ぶこと: 窓が酒場マットの札を選ぶと、`turn::fire` が `call` で呼ぶ。札をマットから場に、新しい場の記録を持たせて出し（`Zones::enter_play`）、その記録を「この札」にした `Me` を `Fired::me` に入れて、窓が出したトリガーを動かす。使用の数、`Played` の窓、Action の数は動かさない。記録は使用中にしないので、ほかの場の札と同じく数に落とせる。記録が取れない時は何も動かさないが、準備の固定の上限（`pinned_bound`）がそれを起こさない。
- `Step::Call` は作らずに消した。トリガーは窓から作る `Fired` を受け取り、`Fired` はフレームに持たない（B2）。計画した手順にすると、場に出した後でトリガーに `Fired` を渡す道がない。そこで、呼ぶことは `fire` の中の一続きの動きにした。
- 自分を動かす指示: `Step::MoveThis` は `me.this()` を読む。`This::InPlay` なら `Move::LeavePlay(me.host, 酒場マット)` で、`PlayRef` は札が場を離れると世代が変わるので、場を離れた札の移動は何もしない（DA p.4 の移動阻止ルール）。種類の数で動かさないので、同じ種類の別の札（呼んで場にある札）は動かない。`This::Supply` と `This::Aside` では何もしない。区画を種類の数で持つ形を変えずに済み、変えたのは移動が読む欄だけである。
- 単位 2（Band of Misfits）に残したこと: Supply の札を置いたまま使う `Me` の `this` を `This::Supply` で作ること（そうすれば Supply の Ratcatcher の酒場への移動は上の決まりで失敗する）。ほかの自分を動かす動詞（自分の廃棄、山へ戻す、山札へ置く、脇に置く）を同じ決まりで書くこと。`EngineFrame::Resolved` の窓を `me.this()` で開くこと（[play-in-place.md](play-in-place.md) の「今の宣言では表せない規則」の 4 と 5）。
- 窓の使用済みの印: `Window::resume` は、選んだ後も区画に残るトリガー（`Live::stays`。手札と場）にだけ印を付ける。酒場の札を手札に同じ種類があるまま呼んで印を付けると、相手に見える窓の欄が手札の中身を示すからである。手札の Moat のような基本セットの源は印を付ける。
- 準備の上限: Ratcatcher の `RUNS` の行は `plan` 3（引く、+1 Action、酒場へ）と `starts` 1（呼んだ後の廃棄の決定。答えると廃棄の手順、その後に廃棄の窓が、一度に1つずつ立つ）。`pins` は 0（呼んだ札の記録は使用中でなく、何も残さない）。Ratcatcher だけの王国の `stack_bound` は 6 である（テスト `the_stack_bound_follows_the_deepest_kind`）。
- 検査の組: `selfcheck::KINGDOM_CARDS` の最後に Ratcatcher を足した（30 種）。札を並びの最後に足すので、`selfcheck::pool(n)` は短い組（基本セットの 26 種、Ratcatcher の前の 29 種）を、その時の並びのまま出す。各例（`selfcheck`、`obscheck`、`batch`）の組の引数は `selfcheck::pool` が受ける大きさ（26、29 から 35）を取り、`batch` の既定は `KINGDOM_CARDS` の全部である。自己検査は Reserve の札が使われた時だけ行 `reserve` を出す（使った対局、呼んだ対局、呼んだ回数、2枚を呼んだターン、Possession のターンの呼び出し、手札が空の呼び出し、Throne Room で使った回数）。
- 照合（`verify_turns::natural`）: 照合の対局の王国は `KINGDOM_CARDS` から選ぶ。Ratcatcher を呼ぶと、ターンの始めの手札が1枚減る。`Spec::start_hand` に、手札がある時の呼び出しの数を引く項を足した（`Spec::trashes`）。比べる時点を「ターンの始めの窓でない最初の決定」から「Start のフェイズでない最初の決定」に替えた（廃棄の決定は Start のフェイズの中で尋ねる）。Ratcatcher のない対局では、どちらも同じ時点である。`NATURAL_POOL` で組を選べ、新しい数え `start_trashes` を出す。組に Ratcatcher がある時、全部の実行も、CI が動かす小さい実行も、`start_trashes` が 0 でないことを求める。

## Band of Misfits の単位（置いたまま使うこと）

準備は Band of Misfits を受け入れる。規則は [dark_ages.md](../rules/cards/dark_ages.md) の Band of Misfits の節、手順とテストの表は [play-in-place.md](play-in-place.md) の「コードがすべきこと」の単位 2 の行にある。

### Band of Misfits の単位で決めたこと

- 置いたまま使う手順: `Step::PlaySupply { card, me }` は、`me`（場の Band of Misfits）の `host` をそのまま持ち、`this` を `This::Supply`、`card` を Supply の札にした `Me` を作り、手札から使う使用と同じ `plan_play` に渡す。使用は Supply の札の種類で `Turn::played` に1つ数え、Band of Misfits の使用は別に1つ数える。Supply の札は動かない。Way の決定は `plan_play` の中で出るので、Way の札が入る単位 5 では、置いたまま使う使用にも同じ所で出る。
- 使用の名指し方: `Played` の窓は、`me.this()` が `This::InPlay` なら `About::Play(me.host)`、置いたまま使う使用なら新しい `About::InPlace(種類)` で開く。窓が作る `Fired::play` は `PlayId { owner, card, at: PlayAt::InPlace }` である。`PlayAt` は、使用がどこに立つか（窓の中で場にある、窓の中で場を離れた、使用が全部終わった、置いたまま）を言う。「使った時」の効果は Supply の札の種類を読み、Band of Misfits を読まない。カードは `PlayId::at` を読めない（`check_mutations.sh` の `card_reads_a_play_s_record`）。`Step::Replay` の `target` は `PlayId` で、置いたままの使用には何もしない。採らなかった形: (1) `PlayAt` に Band of Misfits の記録を入れる。`Me::host` と同じ意味になるが、使い直しの的が Band of Misfits になり、場にない使用を場の使用と区別できない。(2) `About::Play` に種類を足す。窓の欄が1バイト増え、`Attack` の窓まで形が変わる。(3) `About` に `Me` を持たせる。`Me` は 6 バイトで、窓が作る `Fired::play` が読むのは窓のプレイヤーと札の種類だけなので、`InPlace(種類)` で足りる。`PlayRef` と場の記録の表は変えていない。
- `ActionResolved` の窓: `EngineFrame::Resolved` は `Me::in_play` が場の記録を返し、それがまだ場にある Action の時だけ窓を開く。置いたまま使う使用には開かないので、Royal Carriage は Supply の札に呼べず、内側の使用の終わりに Band of Misfits へ早く呼ぶこともできない（AD p.14、BM場外）。Band of Misfits の使用の終わりには、今までどおり開く。`NextPlay` も `me.this()` を読む。場の記録の使用は、使い直しの種類を記録から取り、最後に記録の使用中の印を外す。置いたまま使う使用（`This::Supply`）は種類を `Me::card` から取り、使用中の印に触れない（印は外側の Band of Misfits の使用のもので、まだ終わっていない）。単位 1 のレビューが測った「`NextPlay` が使い直しの種類を `me.host` の記録から取る」所はこれで直った。
- Attack の窓: 置いたまま使う Attack（Supply の Militia）の `AttackPlayed` の窓は `About::Play(me.host)` のままで、相手が影響を受けない印は、窓の下で待つ Supply の札の使用の `Me` に付く。Band of Misfits が場を離れていても効き、Throne Room で2回使っても混ざらない。
- 自分を動かす指示: `Plan` の手順で `Me` を受け取り「この札」を動かすのは `to_tavern`、`to_island_mat`、`to_pile`、`trash_this` だけである（`grep -n 'fn [a-z_]*(&mut self, [a-z]*: Me' engine/src/card.rs` は `to_tavern`、`to_island_mat`、`trash_this`、`to_pile`、`hex_others`、`hold_until_next_turn`、`play_aside` を出し、動かすのは初めの4つだけ）。ほかの移動は種類と区画で札を名指すが、受け入れる札のカードのコードで `Loc::InPlay` を名指す所はない（テストを除いて検索して 0 件）。`Step::MoveThis` は `me.this()` を読み、`This::Supply` では何もしない。
- 選べる札: `Choose::allows` は関数 `eligible` を呼ぶ。Action で、Command でも Duration でもなく（E25表）、コストが全部の部分で小さい（Q-0008）。Supply の札の種別とコストは `types_of` と `cost_of` で読む。Inheritance を買った人のターンの Estate は Command なので選べない。
- Q-0020（ユーザーの答え B、2026-12-17）: 決める所は `Plan::play` の1つの `match` である。使う札（`by`）が場の記録なら、今までどおり使った札の `keeps` に入り、2回目からの使用も後のターンのものを残す。使う札が置いたまま使われた札（Supply の Throne Room）なら、`keeps` に何も足さず、`Step::Play::repeats_last` を偽にする。偽の時、2回目からの使用の `EngineFrame::Playing::lasts` が偽になり、フックが書いた後のターンのための項目（`next_turn` の保留効果と、場に残すだけの項目）を、その場で落とす（`Steps::drop_lasting`）。このターンのための項目（Merchant のような）は残す。Band of Misfits は `keeps` に入らないので、Clean-up で場を離れる。限界: 落とすのは、フックが直接書いた項目だけである。決定の答えから後のターンのことを書く札（Haven、Barge）は、使用の時の `Hook::lasts` を決定の型に持たせ、偽なら書かない。続き（`then`）から後のターンの項目を書く Duration は、受け入れる札にない。そうした札が入る単位は、同じように `lasts` を運ぶか、保留効果の項目に印を付ける。使い直した場の札が後で場を離れた時の分は、`Share` が落とす（[kernel-extensions.md](kernel-extensions.md)、[seaside.md](../rules/cards/seaside.md) の「場を離れた Duration」）。
- 準備の上限: `RUNS` の行は `plan` 1（選ぶ決定）、`cont` 1（答えの手順）、`pins` 1、新しい列 `in_place`。Band of Misfits は何も `keeps` しないので、使用中の間だけ自分を固定する（Vassal と同じ 1）。`in_place` の札の1枚は、入れ子の使用の鎖で2段になる（自分と、置いたまま使う使用。同じ Supply の Throne Room は鎖の中で何度も使える）。`card_players` はそれを2倍に数える。Band of Misfits だけの王国の `stack_bound` は 25（`the_stack_bound_follows_the_deepest_kind`）、`pinned_bound` は 11。固定の上限が最も大きい王国は、Throne Room、Vassal、Caravan、Outpost、Band of Misfits で 51、Royal Carriage を足して 61 で、どちらも `IN_PLAY_CAP`（256）より小さい（`each_copy_pins_the_records_of_its_row`）。
- 検査の組: `selfcheck::KINGDOM_CARDS` の最後に Band of Misfits を足した（31 種）。`selfcheck::pool(30)` は Band of Misfits の前の並びを出す。自己検査は、Band of Misfits の選んだ札の使用を、選んだ札の1回の使用として数える（`plays_of`）。選べる山が1つだけの時は、実行のループが自分で答え、決定を返さない（`auto_single`）。この単位の最初の 100,000 局の実行（シード 20261216）は、その使用を数えずに `invariant_failures=32`（Uniform）と `98`（Greedy）を出した（最初の例 `game 266: Remodel played 1 times, counted 0`）。そこで、測る `Steps` が、ループが自分で答えた決定と答えを記録し（`Steps::take_auto`。測らない時は何も記録せず、対局は変わらない）、自己検査がそれも数えるようにした（テスト `a_choice_the_run_loop_makes_itself_is_counted`）。行 `misfits` の数も、ループが自分で答えた選択を数える（記録に、その時のターンの種類と、選択を問うた札の使用を足した。`Auto`。テスト `the_misfits_counters_count_a_choice_the_run_loop_makes_itself`）。Band of Misfits が使われた時だけ行 `misfits` を出す（使った対局、Supply の Throne Room と Ratcatcher を選んだ回数、Throne Room が手札の Band of Misfits を使った回数、Supply の Throne Room が手札の Duration を使った回数、Possession のターンの選択）。
- 照合（`verify_turns::natural`）: 照合の対局も 31 種から選ぶ。照合の `Tracker` に、Band of Misfits の選んだ札（Supply の Throne Room なら、場にない Throne Room の1回の問い）と、Supply の Throne Room が2回使う Caravan の2回目の引きを失うこと（Q-0020 の答え B と E25持続 の読み）を足した。あわせて、実行のループが自分で答えた決定も `Tracker` に渡す（`Steps::take_auto`）。選べる山が1つの時の Band of Misfits の選択は決定として返らないためである。
- 組に左右されるテスト: `batch.rs` の2つのテストは、乱数で選ぶ王国の標本の性質を確かめる。31 種では、`every_row_is_the_deciding_player_s_observation_and_done_rows_carry_results` の終わった対局が 4（求めは 5 以上）になったので、1行の手数を 400 から 500 にした（終わった対局 13、食い違い 0）。`the_kinds_include_a_kind_the_viewer_can_only_count_as_unknown` が探す場合はまれなので、31 種の全部の組のまま、局数を 40 から 80 にした（最初の直しで30 種の組に留めたのは、検査を狭めて通すことだったので、やめた）。


## Overlord と Debt の単位

準備は Overlord を受け入れる。規則は [empires.md](../rules/cards/empires.md)、手順の表は [play-in-place.md](play-in-place.md) の「コードがすべきこと」の単位 4 の行にある。

### Debt を返せる決定（モデル）

Debt の返済は、1つの関数 `turn::offers_debt(state, subject)` が決める。読むのは、決定の主（`subject`、その決定が誰のためのものか）、手番のプレイヤー、そのプレイヤーの Debt、そのターンのコインだけである。カードのコードは何もしない。決定の合法手は `Frame::legal`（`frame.rs` の `impl Paused for Frame`）が作る。決定自身の合法手を並べた後で、自身の合法手が1つ以上あり、`offers_debt` が真なら、最後に `Choice::PAY_DEBT` を足す。`Frame::answer` は、その手を受けると 1 コインと Debt 1つを減らし（`turn::pay_off_debt`）、Buy を使わず、同じフレームを積みに戻す（`Answered::Stays`）。同じ決定がもう一度尋ねられる。

| 決定の種類 | 決定の主 | 返す手が出るか |
|---|---|---|
| Action フェイズ、財宝、購入、Night のフェイズの決定（`Asker::Turn(phase)`、step 0） | 手番のプレイヤー | 出る（Debt が 1 以上、コインが 1 以上の時） |
| 手番のプレイヤーへの窓（Royal Carriage を呼ぶ窓、ターンの始めの Ratcatcher の窓。`Asker::Turn(_)`、step 1） | 手番のプレイヤー | 出る（同じ条件） |
| 手番のプレイヤーのカードの決定（Workshop の獲得、Overlord と Band of Misfits の選択、Throne Room の選択など） | 手番のプレイヤー | 出る（同じ条件） |
| 相手のプレイヤーの決定（Militia で捨てる、Moat を見せる、Bureaucrat で置く） | 相手 | 出ない。相手のターンでないので、相手の Debt も手番のプレイヤーの Debt も返せない |
| Possession のターンの、操られた人の決定（操る人が答える） | 操られた人（手番のプレイヤー） | 出る。返すのは操られた人の Debt で、使うのはそのターンのコインである |
| カードがコインを減らす直前の決定（Poor House、`MayAct`） | 手番のプレイヤー | 出る。返す手が出る時にだけ尋ねる |
| 自身の合法手がない決定（選べる山のない Overlord の選択など） | だれでも | 出ない。決定にならずに効果が終わる（返す手だけの決定を作らない） |

- 数え方: 返す手は、その決定の合法手の最後に1つだけ足す。カードとフェイズの決定自身のモードは 0 から 5 で（`modes!` の検査。財宝の決定の「全部出す」はモード 0）、モード 6 と 7 を使わない。テスト `the_last_mode_means_paying_off_debt_at_every_decision_kind`（`selfcheck.rs`）が、両方の手の対局で返る全部の決定（29 の種類）を、そのままの状態と手番のプレイヤーに Debt 1 とコイン 1 以上を与えた状態で歩き、返す手が `offers_debt` の通りにちょうど1回出ることを確かめる。決定自身の答えがモード 7 を使えば、2回出るか、出ないはずの所で出て落ちる。
- 採らなかった形: (1) `BuyAnswer::PayDebt` のように、決定の答えの型ごとに返す手を足す。Q-0021 の答え B では全部の決定が要るので、全部の答えの型とカードに同じ枝が要る。(2) 返す手に新しい番号を足す（行動空間 793）。行動空間の形が変わる。今の番号 0（`PAY_DEBT_MODE`）は、財宝の決定の「全部出す」（モード 0）と Sentry の「廃棄する」（モード 0）とぶつかる。統括の判断で、モード 7 を取り置いた。
- `Rules::auto_single` と A1: 返す手が出る決定は合法手が2つ以上なので、実行のループは自分で答えず、呼び出し側に返す。決定自身の答えが1つしかなくても返す。返した後で Debt かコインが 0 になり、決定自身の答えが1つだけになれば、ループはそれを自分で答える。A1 の決まり（ターンの最初の決定を返す）は変わらない。返す手は決定を増やすだけで、どのターンにも Action フェイズの決定がある性質は変わらないので、`step` は2ターン以内に戻る。
- 買うこと: コストの Debt の部分は、そのターンの操る人（`Turn::controller`、ふだんは手番のプレイヤー）の Debt になる。コインと Potion の部分は今までどおり払う。手番のプレイヤーが Debt を持つ間、購入の決定は札も Event も出さない（Stop と返す手だけ）。Debt を持ったままターンを終えてよい。
- Possession: 支配ターンに得たトークンのうち、Debt だけを操る人が得る（Possession のページ、Dominion-Empires-Rules p.4 の Possession の注）。支配ターンに操られた人が持つ Debt は手番のプレイヤーの Debt なので購入を止め、そのターンのコインで返せる（Possession のページの戦略の節が、支配ターンに Debt を抱えていると返さない限り買えないと書く。返すのが誰の決定かを直接書いた文はないので、この部分は読みである。下の「読み」）。操る人自身の Debt は、自分のターンでないので返せない。テスト `in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt`。
- Possession の読み（買った後）: 支配ターンに買った札の Debt は操る人が受け取るので、操られた人は（前から Debt を持たなければ）Debt を持たないままで、そのターンにもう一度買える。購入を止めるのは手番のプレイヤー（操られた人）の Debt である（`BuyAnswer`、`turn.rs` の `s.tokens[t.player]`）。直接書いた出典はないので読みである。テスト `in_a_possessed_turn_the_possessed_player_buys_again_after_buying_debt`。
- 1枚のカードの2つの指示の間: コインを与えた後に減らすカードでは、減らす前に返せなければならない（Q-0021 の回答の例）。コインを減らす動詞は `Plan::lose_coins` だけで、これが減らす手順の直前に決定 `MayAct` を置く。動詞に含めたので、カードがこの決定を忘れて減らすことはできない。
  - 自身の答えは Stop（続ける）1つで、カードが名指した行い（`turn::Act`）ができる間だけある。できなければ、合法手のない決定として、尋ねずに終わる。行うと同じ決定に戻り、まだできればもう一度尋ねる。
  - `lose_coins` が名指すのは、あるコインで Debt を返すこと（`Act::PayDebt`）である。減らす数が 0 なら置かない。
  - ほかの札は `Plan::may_act` で自分で置く。名指せる行いは、ほかに、Coffers のコインも使って Debt を返すこと（`Act::PayDebtFromCoffers`。Debt があるかを読む札のため）と、Coffers を使うこと（`Act::SpendCoffers`。コインを読む札のため）がある。使う札はまだない。
  - 指示を2回たどる使用（Reckless）と2回の使用（Throne Room）では、カードの指示の中にあるこの決定が、そのたびに尋ねられる。たどる間や使用の間に別の決定は置かない。受け入れた札に、始めに Debt、コイン、Coffers、Villagers を読むものがないからである。Poor House も、1回目に残ったコインは2回目の決定までそのまま残る。始めに読む札は、読む前に自分で `may_act` を置く。
  - 決定の種類は、減らすカードの `Asker::Card` で、番号はそのカードの `frames!` の数（自身の決定の次）である。Poor House は 1。符号化の行には、ほかの決定と同じ `asker` と `step` で入り、欄は増えない。
  - 主は手番のプレイヤーである。減るのはそのターンのコインだからで、支配ターンなら操る人が答える。
  - Coffers と Villagers のためには尋ねない。Coffers を減らす前に使っても、減らした後に使うより手元のコインが多くなることはない（減った後の数は 0 で止まるだけである）。Villagers はコインを与えない。
- 同じ形のほかの読み: 決定の答えと別にいつでもできることは Debt の返済、Coffers、Villagers の3つで、変わるのは Debt、コイン、Coffers、Villagers、Action の数と、-1 コインのトークンだけである。受け入れた札で、指示の途中にこれらを読むか減らすものは `lose_coins` を使う Poor House だけである。次の数は、2つの指示の間に手番のプレイヤーが変えられない。
  - 手札の枚数や中身を数える札（Library、Jack of All Trades、Minion、Marquis、First Mate、Way of the Mole、Way of the Owl、Tactician、Poor House の財宝の数など）。
  - 場の札、廃棄置き場、使った数を数える札（Bank、Forager、Stampede、Crossroads、Merchant など）。
  - Buy の数とコストの減り。Buy を使うのは購入の決定だけで、Villagers を使うのは Action フェイズの決定だけである。

### Overlord と、消した「なる」形

- Overlord は `Plan::play_supply` を使う。`Choose::allows` は関数 `eligible`（Action で、Command でも Duration でもなく、コストが全部の部分で 5 コイン以下）。手順、使用の名指し方、`ActionResolved` の窓、自分を動かす指示が失敗することは、Band of Misfits の単位で作ったものをそのまま使う。Throne Room と Royal Carriage で使い直すと、使い直すたびに `Choose` が尋ねる。
- 消したもの: `Step::Become`、`Plan::become_card`、`State::acting_as`、`Zones::act_as`、`Played::acts_as`（とその読み手 `Played::acts_as()`）、`Zones::pinned` の「別の札として振る舞う記録」の項、`frame.rs` の届かない欄の `Become`。これらを使うものは残っていない（`rg 'acts_as|act_as|acting_as|become_card|Become'` は `engine/` で 0 件）。`Played` は 10 バイトから 8 バイトに、場の記録 256 の表 `InPlay` は 2,752 から 2,240 バイトに、`State` は 10,422 から 9,910 バイトになった（`cargo test --locked --lib print_sizes -- --nocapture` を main の `f01d634` とこの頭で1回ずつ。`Observation` は 10,554 から 10,042）。
- 購入の答え `BuyAnswer::PayDebt` と `PAY_DEBT_MODE` も消した。返すのは上の一般の手である。
- 準備: `RUNS` の行は Band of Misfits と同じ `plan` 1、`cont` 1、`pins` 1、`in_place`。

### 観測と符号化

Debt は公開である（Dominion-Empires-Rules p.4）。観測は前から `Tokens` を全部持つ（公開の部分。二つの世界の検査で Debt の違いは公開の違いとして比べる）。符号化の行は Debt（`debt`）と、進行中のターンに残るコイン（`turn_coins`）を持つ（下の「符号化の行の単位」）。

### 観測の場の記録

- 決まり: 観測が場の記録について持つのは、今場にある記録を公開の事実として読んだものだけである（`Zones::canonical_records`、`State::observe` の写しだけに使い、エンジンの状態は変えない）。
  - 空いた番号は `Played::EMPTY`（世代 0）で、前の記録の世代も残りの欄も持たない。
  - 場にある記録は世代 0 で前に詰め、並びは記録が何であるか（持ち主、札、Moat で守られた人、使用中か）、その記録を指すフレームと保留効果の場所、`by` と `kept` で指す記録と指される記録からの色の細分化の順の鍵で決める。使う時の番号は空いている最も小さい番号なので、前に場を離れた記録で変わるが、この並びは変わらない。細分化で分けられない記録の間だけ、元の番号の順で決める。
  - 参照: `by` と `kept` は動かした番号を指し、フレームの中の `PlayRef`（`Hidden::record` が全部のフレームと手順の欄を渡す。`holds!` の公開の欄の `Me` も）と保留効果の `Share` は `Relabel` で動かす。場にない記録を指す `PlayRef` は、1つの古い値 `STALE` になる。エンジンの中では何も変わらない（`State` は `Copy` のまま、古い `PlayRef` は世代で古いと分かる）。
  - 符号化の版 1 は場の記録を持たない（`encode.rs` は `Zone::InPlay` を種類ごとの数で読むだけである。`grep -nE '\.gen\b|PlayRef|play\.cards|Played' engine/src/encode.rs engine/src/batch.rs python/rust/lib.rs` は 0 件）。版も並びも変えていない。
- テストと仕込み: `a_record_played_and_released_in_one_world_only_leaves_no_trace`（`obscheck.rs`、Debt なしで組んだ組。前から漏れていたことも示す）、`the_records_in_play_are_observed_as_they_are_now_and_not_as_they_came`（`observe.rs`、空いた記録に別の世代と古い欄を書いた状態と、同じ2枚を逆の順に使った状態が、両方の見る側で同じ観測になる）。`check_mutations.sh` の `observe_copies_the_records_as_they_are`（写しをそのまま使う）と `observe_keeps_the_records_in_index_order`（並びを番号の順にする）。
- 正規の形を安くした（`Zones::canonical_records`）。作業の表は場にある記録の数（16、64、256 のどれか）にし、場所はフレームを隠す1回の歩き（`Mask::frames`）で、記録の順位（`HostSet::rank`）で数える。並びの鍵は、記録が何であるか、場所、細分化した色の順で、`by` と `kept` のない時（速い道）は細分化しない。細分化は `by` と `kept` だけを読むので、ない時は前の二つが分けない記録を分けない。どちらの道も同じ並びになることはテスト `the_fast_and_the_slow_path_of_the_canonical_records_agree`（乱数の対局の全部の決定で、両方の見る側の観測が等しい）で、つながりだけで分かれる記録はテスト `records_told_apart_only_by_a_link_observe_alike_wherever_they_sit` で確かめ、速い道をつながりのある時にも取る仕込み `canonical_records_fast_with_a_link` はこのテストで落ちる。
## M1 が動かす仕組みの通し

grounding の表の行ごとに、どの型で表すかを書く。Throne Room と Caravan、Outpost、Possession の3項目は試金石の第1群の単位で動かした（下の「試金石の第1群」の節）。Moat から Gardens までの基本セットの項目は基本セットの単位で動かした。残りは設計の意図で、動かしていない。

- Throne Room と Caravan: `ActionPhase` が Throne Room を選ばせる。`Choose`（`Option<Slot>`）で Caravan を選ぶと `Step::Play { times: 2, by: Throne Room }`。Caravan が場に入り、Throne Room が Caravan の `keeps` に入る。1回目の使用で `at_next_turn` が保留効果を登録し、2回目は同じ値なので同じ項目の数が 2 になる。Clean-up で、保留効果のホストの Caravan と、その `keeps` の Throne Room が残る。
- Outpost: 使うと、印を立て、`cleanup_draw(3)` と `extra_turn(Outpost)` をいつも書く（2023 年のエラッタ）。`turn_has(Flag::OutpostPlayed)` と `previous_turn_was_mine` を読み、そのターンの最初の Outpost で前のターンが自分のものでなければ `hold_until_next_turn(me)` も書く。これは場に残すだけの項目で、窓には出ず、次のターンの始めに消える（Seaside2nd の PDF 3 ページ目、5 ページ目）。追加ターンを行うかは、列が取る時に決める。
- Possession: `extra_turn(Possessed)`。そのターンに得た追加ターンは、ターンが終わった時に列の最後に入る。Outpost のターンが先、Possession のターンが後である（Dominion-Alchemy-Rules の PDF 5 ページ目）。Possession のターンは1ターンに1つで、同じ人の追加ターンの直後なら取らずに列から外す（2023 年のエラッタ）。そのターン、`State::actor` が所有者を返し、獲得は手順の中で所有者の捨て札に行き、廃棄は `PossessedTrash` に置かれ、Clean-up の後に戻る。Potion は `Cost::potion` と `Turn::potions`。
- Ratcatcher と Royal Carriage: 使うと `to_tavern` で酒場マットへ。`TRIGGERS` が `Live::Tavern` で働く。窓で選ぶと、`fire` が札を場に出し、呼んだ札の `Me` を `Fired::me` に入れてトリガーを動かす（Ratcatcher の単位で動かした）。Ratcatcher はターンの始めの窓で手札を1枚廃棄し、Royal Carriage は `When::ActionResolved` の窓（使ったカードが場に残っている時だけ）で、`Fired::play` を的に `Plan::replay(target, me)` を書く。酒場の札は窓で使用済みにしないので、2枚目も同じ窓で呼べる。
- Inheritance（Inheritance の単位で動かした）: 購入の答え `BuyAnswer::Event`（行動空間の番号は Inheritance のカード番号、増えない）。Buy が残り、7 コインがあり、Debt がない時だけ出る。`Behavior::ONCE_PER_GAME` なので、`Tokens::events_used` の印が立った後は出ない。`EngineFrame::Event` が払い、印を立て、ログに購入を書き、`BUY` フックを動かす。獲得ではない。フックは `Step::Inherit { card: None }` で購入を `Tokens::inherited`（`Heir::Bought`）に記し、Supply の Action で Command でも Duration でもなく、コストが 4 コイン以下で Potion も Debt もない札を必ず選ばせる。選べる札がなければ尋ねずに終わる。選んだ札は `Step::Inherit { card: Some }` が長く脇に置く記録（持ち主あり）にする。その後、そのプレイヤーのターンの間（操られたターンも、そのプレイヤーのターン）、`types_of` は全部の Estate に Action と Command を足す。Estate を使うと、Estate が場に出て（`Play::Entered`）、その `PLAY` が `Step::PlayAside { me, card }` で、使ったプレイヤーの脇の札を `This::Aside` で1回使う（`Play::Aside`）。脇の札は動かず、自分を動かす指示は何もしない。Way がある対局では、Estate の使用に Way を尋ね、脇の札の使用には尋ねない（`docs/rules/cards/adventures.md` の Inheritance）。
- Druid: 準備で Boon の山から3つを `FateDecks::druid` に表向きに置く。答えの型は `Boon`（`BOONS` の番号）で、`Choice::Card` にその Boon のカード番号を出す。`receive_druid_boon` が受け取り、Boon は Druid の脇に残る（下の「Druid と Boon の単位」）。
- Werewolf: `phase()` が Night なら `hex_others(me)`。Hex を1枚だけめくり、この使用で守られていない各相手がそれに従う（Dominion-Nocturne-Rules の PDF 3 ページ目）。Night でなければ3枚引く。どちらでも Attack なので Moat の窓が開く。
- Hex から来る State と Turn の印: `take_state` が `Tokens::states` に印を立て、同じカードの裏の面を外す。Buy フェイズの始め（`When::BuyPhaseStart`、Action フェイズの終わりで最初の財宝の前）に、State のカード `Envious / Deluded` のトリガー（`Live::Held`）が `return_state` で返し、`Flag::NoActionBuys` か `Flag::EnviousTreasure` を立てる。購入の候補と、Silver と Gold が読む `turn_has` に効く（Dominion-Nocturne-Rules の PDF 10 ページ目）。Miserable と Twice Miserable は `SCORE` で終わりに引かれる。
- Pooka と Cursed Gold: Pooka の `COMPANIONS` が Heirloom の Cursed Gold を名指しし、準備が初期の Copper を1枚置き換える（下の「Tomb と Pooka の単位」）。Cursed Gold は `Autoplay::Unsafe` で、まとめて出すモードでは出ない。
- Way of the Mouse（Way of the Mouse の単位で動かした）: `Kingdom::from_names(piles, ["Way of the Mouse"])` の後に `with_mouse(名前)` で脇の札を名指す。準備は、王国にある札、2 か 3 コインでない札、Duration、Command、Action でない札、エンジンが動かさない札、Way のない名指しを `SetupError::Mouse` で拒み、名指しのない Way は `start` で拒む。脇の札は種類の最後の `Slot` になり、山を持たず、持ち主のない長く脇に置く記録（`Zones::set_aside_for_game`）として両者に見え、`Landscapes::mouse` がその種類を持つ。Action の札の使用ごとに、`Played` の窓の後で `ChooseWay` を尋ねる（答えは Stop が札の指示、`Choice::Card(Way の札番号)` が Way。行動空間の番号は増えない。2つの答えがいつもあるので、規則が自分で答えることはない）。Way を選ぶと、`WAY` フックが `Step::PlayAside` を書き、脇の札を `This::Aside` で1回使う。その使用には Way を尋ねない（Q-0019）。札の指示は動かないので、Way だけで使った Duration は保留効果を登録せず、Clean-up で捨てる（Dominion-Menagerie-Rules の PDF 3 ページ目、14 ページ目）。ログは `view::Play::Aside`、観測の確かめの動詞は「play aside」。
- Trait（Cheap、Reckless）: 各カードの `TraitRule` を、`State::traits_of(山)` が読む。Cheap は `cost_of` で 1 下げ、Reckless は `Playing { follow: 2 }` と、Clean-up での山への返却（`Move::ReturnFromPlay`）。どの山に付くかは `Kingdom::with_trait` で名指す（下の「Trait の単位」）。
- Band of Misfits と Overlord: F1 のとおり。どちらも `Plan::play_supply` で Supply の札を置いたまま使い、Throne Room や Royal Carriage で使い直すたびに選び直す（Q-0007）。Debt は `Cost::debt` と `Tokens::debt`、返済は手番のプレイヤーのどの決定でも出る `Choice::PAY_DEBT`（Q-0021 の答え B。下の「Overlord と Debt の単位」）。
- Tomb: ランドスケープの `TRIGGERS`（`When::Trash`、`Live::Table`）。`add_vp` は Possession のターンでも、受け取る人に行く（所有者に行くトークンは Debt だけ。2023 年のエラッタ）。発火は「Tomb と Pooka の単位」にある。
- Merchant: `this_turn(owner, When::Played, FirstSilver)`。`wants` が、`Fired::play` が持ち主（`Fired::player`）の Silver で、このターン初めての Silver（`played_this_turn == 1`）の時だけ働く。2枚の Merchant は同じ値なので、数 2 の1項目になる。
- Moat、Militia、Bureaucrat、Bandit、Witch: Attack を使うと、効果の前に各相手の `Window(AttackPlayed)` を開く。Moat は `Fired::attack` を `unaffected` に渡して印を付け、`EachOther` が飛ばす。Militia は集合を選ばせ、Bureaucrat は `reveal_topdeck` で見せながら山札の上へ（手札に勝利点が無ければ手札全部を公開）、Bandit は上の2枚を表向きの脇の群に出して選ばせ、残りを捨てる。Witch は Curse の獲得。
- Sentry、Library、Harbinger、Vassal、Artisan: Sentry は上の2枚を見て、位置ごとに廃棄、捨てる、戻すを選び、2枚とも戻して種類が違えば順を選ぶ（`place_known`）。見た札のない位置は尋ねない。Library は `draw(..).after(..)` で1枚ずつ引き、Action なら脇に置くかを尋ねる。Harbinger は捨て札から山札の上へ。Vassal は山札の上を表向きに捨て、`after` で受け取り、Action なら使うかを尋ねる。Artisan は手札への獲得と、手札から山札の上への移動。
- Cellar、Chapel、Poacher、Council Room、Gardens: Cellar は集合を捨ててその枚数を引く。Chapel は 4 枚までの集合を廃棄する。Poacher の集合の大きさは、選ぶ時点の空の Supply の山の数（`empty_supply_piles`）と手札の少ない方。Council Room は相手にも1枚引かせる。Gardens は `owned`（手札、山札、捨て札、場、マット、脇の札）を 10 で割る。

## 審査の9つの負荷ケース

型の上で追ったものである。1 は試金石の第1群の単位で動かした（テスト `of_two_throne_rooms_only_the_one_that_played_the_caravan_stays`）。2 のうち Militia、操る人の Moat、獲得は同じ単位で動かした（`engine/src/cards/alchemy/possession.rs` のテスト）。2 の Band of Misfits を Possession のターンに使うテストはない。5 の Reckless と Cheap は Trait の単位で動かした（`engine/src/cards/plunder/` のテスト）。6 は、準備がそのカードを受け入れないので動かしていない。

1. Throne Room が Throne Room を使い、それが Caravan と Village を使う: TR2 は Caravan と Village の `keeps` に、TR1 は TR2 の `keeps` に入る。Caravan は保留効果のホストなので残り、Caravan を直接使った TR2 も残る。TR1 は Caravan を直接使っていないので、そのターンの Clean-up で捨てる。Village も残らない。保留効果は同じ値なので1項目で数が 2、ホストはどちらも Caravan。
2. Possession のターンに Militia、所有者の Moat、Band of Misfits、獲得: 決定は所有者が答える。Militia の窓は所有者のもので、所有者が自分の Moat を出す（Dominion-Alchemy-Rules の PDF 5 ページ目）。Band of Misfits は Supply の札を `types_of` で見る。獲得は所有者の捨て札へ行き先ごと変わる（F7）。勝利点トークンは操られた人に残り、Debt だけが所有者に行く（2023 年のエラッタ）。
3. Sentry で1枚廃棄、1枚戻した後、5枚引く途中でシャッフル: 戻した札は本人だけが知る山札の位置。引く手順は1枚ずつ取り、山札が空になった所でシャッフルの窓を通る。捨て札の見た印は消える。相手は廃棄された札だけを知る。山札の札を捨て札へ送ってからシャッフルする操作は、1枚ずつにすると結果が変わるので、そうした動詞は一括の手順にする。
4. Library で Action を脇に置きながら山札が尽きる: 脇の札は表向きの群（数）にあり、シャッフルに入らない（Dominion2nd の PDF 13 ページ目）。引いた札は `after` の続きが受け取る。最後に `discard_aside` が群を捨てる。
5. ターンの始めに Caravan、酒場の Ratcatcher、Reckless か Cheap の山: 窓の候補は Caravan（保留効果）と Ratcatcher（酒場の札）の2つで、本人が順を選ぶ。必須の Caravan が残る間は Stop を出さない。Caravan と Ratcatcher の分は Ratcatcher の単位で動かした（テスト `with_caravan_s_draw_waiting_the_player_orders_the_call_and_the_draw`）。Reckless と Cheap はターンの始めの効果ではない。後の拡張のランドスケープや State の始めの効果も `Source` で同じ窓に並ぶ。
6. Night の Werewolf と、山札を公開させる Hex、State を与える Hex: Hex は1枚だけめくり、各相手が従う（`hex_others`）。12 枚の Hex はこの回でカードのファイルにした。War は `reveal_top(..).after(..)` を繰り返し、Famine は `reveal_top`、`discard_aside_of(Action)`、`shuffle_aside_into_deck`、Bad Omens は `deck_to_discard` の後に `discard_to_deck_shown` と `reveal_discard`、Haunting は `topdeck`、Delusion と Envy と Misery は `take_state`。Deluded と Envious は Buy フェイズの始めの窓で返され、印になる。
7. Inheritance の Estate を Throne Room で使う、Band of Misfits の対象に Estate: 買った人のターンには、Throne Room の `allows` が `types_of` で Estate を Action と見て、Estate を2回使い、毎回脇の札を使う。Band of Misfits と Overlord は、Estate の山が Command なので選べない（G6）。Inheritance の単位で動かした（テスト `throne_room_plays_an_estate_twice`、`band_of_misfits_and_overlord_cannot_play_an_estate`）。
8. 後のマイルストーン: 下の「後のマイルストーンの仕組み」。
9. AI の側: サンプリングは観測を1回コピーし、相手の見えない位置に `unknown` の数から配る。状態に未来がないので、ノードごとに新しい `Chance` で進められる。観測とサンプリングはどの決定点でも定義する。相手の決定点では、フレームの宣言どおりに札を隠し、止まった決定に手がある配り方だけを引く（統合の単位）。観測の単位でも統合の単位でも、どの決定点でも両方の見る側について往復を確かめた。費用は暫定で測った（「観測、サンプリング、ログ（観測の単位）」）。

## 場の記録の容量

場の札のうち区別の要るもの（Throne Room と、それが使った札。後の効果を持つ Duration）は `IN_PLAY_CAP` の記録の表に入り、ほかは数に落ちる。入れ子の使用は1段ごとにフレームの積み（`STACK_CAP`）を1つ使う。準備は王国ごとの上限 `pinned_bound` と `stack_bound` が容量を超える王国を拒む。この節は、記録が区別を要る間、全部の拡張で要る数、その数に合わせた表の形、測った費用、カードの単位が守ることを書く。

### 規則

記録が区別を要るのは、次のどれかの間だけである（`Zones::pinned`）。

1. 使用中（`InPlay::busy`）。使用か、使用の後の窓が開いている。Throne Room の2回目の使用も、Royal Carriage の呼び出しによる使用も、使われる札の使用中の間に起きる（`EngineFrame::NextPlay` が `plays_left` を数え終えるまで使用中は外れない。Royal Carriage はその札の `ActionResolved` の窓で呼ばれる）。
2. 保留効果のホスト。
3. ホストか使用中の札を、使ったか使い直した札（`staying` をホストと使用中の記録に掛けたもの）。ホストを使った札はクリーンアップで一緒に残る。使用中の札を使った札は、その使用が後の効果を登録すれば残る札になるので、使用が終わるまで固定する。

「使った」「使い直した」は `Zones::keep` が記録する（G2）。表は記録ごとに2つの番号を持つ: `by` はその記録を場に入れた使用の記録（Throne Room、Band of Misfits）、`kept` はその記録が使い直した記録（Royal Carriage）。記録は1回の使用で場に入るので `by` は1つで足り、Royal Carriage の記録は場にある間に1回だけ呼ばれるので `kept` も1つで足りる。2回使われた Throne Room は2枚の札の `by` に入り、何枚の Royal Carriage が同じ札を使い直しても、それぞれの `kept` に入る。両方が埋まった記録をさらに `keep` すると、`keep` は止まる（その時は記録の形を広げる）。今の札の対局がそこに届かない理由は、`Zones::keep` の注釈に書いた。`keep` を呼ぶのは `Step::Play` だけで、`enter_play` が返したばかりの、保管者のいない記録に対してである。だから `by` が埋まり、`kept` の枝には使い直す札（次の Royal Carriage の単位）だけが入る。入れ子の最も深い鎖でも `kept` が埋まらないことを `the_deepest_chain_reaches_the_stack_bound` が各手で見て、使い直しの形（Throne Room が使った Caravan を2つの記録が使い直す）は `a_record_kept_by_a_throne_room_is_replayed_by_each_record_that_keeps_it` が、2つの保管者のある記録を使い直す記録が止まることは `a_record_that_replays_two_records_with_keepers_stops_the_game` が確かめる。

### 健全である理由

数に落ちた札が区別をまた要るのは、だれかがその記録の取っ手（`PlayRef`）を後で読む時だけである。取っ手を作れるのは `zones.rs` だけで、カードのコードは作れない（B6）。取っ手を持つのは、進行中の使用の `Me`（その札は使用中で固定）と、保留効果の `Share`（固定）である。種類ごとに、全部の拡張で場の札を見る札を `data/cards` の名前で挙げる。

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

- 全体の最悪の王国は Joust、Peasant、Page、Vampire、Urchin、Rats、Hermit、Wizards、Tracker、Townsfolk、Shepherd、Secret Cave の 12 山と、結ばれない組の全部。Treasure を除くと 425 と 424。天井は、記録 471、フレーム 478（鎖の 470 段に最も深い種類の深さを足す）で、テスト `the_ceiling_of_the_conservative_rule_is_what_capacity_py_reports` が上限の関数を通した値を `capacity.py` の値と突き合わせる。容量とは比べない。
- 3人以上の対局はエンジンにない（`Player::COUNT` は 2）。4人の列は、その時に容量が足りるかを見るためである。

### 決めた容量: 記録 256、フレーム 800

`IN_PLAY_CAP = 256`（統括の決定、2026-12-18）、`STACK_CAP = 800`（2026-12-24）。

- フレーム: 800 は、受け入れる札の王国を探して見つけた最大の 776（`kernel-extensions.md`）を持てる。776 は探して見つけた最大で、証明した上限ではない。それを超える王国があれば、準備が拒む（`SetupError::Capacity`）。自身のトリガーを持つ札の廃棄の窓も `WindowEach` にまとめる形（今は Rats の 20 枚が 20 段を取る）は、作っていない。準備の数え方だけをその形に変えると、最も深い3つの王国の 504、568、776 が 487、551、759 になる。17 段は 204 バイトで、`State` の 1% である。対局の速さは変わらず、丸ごとの複製が 1.33 倍になる（下の「フレームの積みの大きさと、測った費用」）。
- 記録: 天井 471 は 256 の上にある。実際の王国はそこに届かない。記録を固定するのは Duration、札を使う札、別の札として振る舞う札だけで、今の札の最悪の王国は、Inheritance も Way もなしで 111、Inheritance があれば 125 である。余りが 131 あるので上げない。

実際の対局が届く深さの `maxima`（Uniform と Greedy で各 20,000 局）。既定の王国カードの組は 33 枚で、Way も Event もない（`KINGDOM_CARDS`。`selfcheck 20000 200 20261219 1000`、引数の組の指定なし）。その組でフレームの積みの最大は Uniform 13、Greedy 12、場の記録の最大は 19 と 26、保留効果の最大は 3 と 4 で、そのときの `stack_bound` は 77 だった。Way と Event を含む 35 枚の組（`selfcheck 20000 200 20261219 1000 35`、release、`CHECK_THREADS=4`）では、フレームの積みは 14 と 17、場の記録は 14 と 35、保留効果は 3 と 4 で、`stack_bound` は 249 だった。13 と 12 は組が 33 枚の時の値で、ほかの組の上限ではない。どちらの組でも、フレームの積みと場の記録の容量より小さい。

上限と、対局が届く深さの差。`selfcheck 20000 0 1 1000`（33 枚の組）と `selfcheck 20000 0 1 1000 0`（準備が受け入れる全部の札）の、Uniform と Greedy を合わせて 40,000 局ずつで、王国ごとの `stack_bound` と、その対局の一番深い積みを比べた（測る時だけ、対局ごとの2つの値を書かせた）。33 枚の組は、深さの中央値 7、最大 11 で、上限の中央値 27、最大 77。プール 0 は、深さの中央値 6、最大 18 で、上限の中央値 18、最大 292。上限が 200 以上の 1,096 局でも、最も深い対局は 14 だった。上限が 10 未満の王国では、深さが上限に届く対局がある。つまり、1つの使用の中の深さ（`stack_bound_of`）に大きな余りはない。余りは鎖の段から来る。上限は、札を使う札の全部の山の全部の札（Way に Vassal を置けば Action の札の全部で1枚2段か3段、Inheritance があれば Estate 14 枚で3段ずつ）が、1つの鎖に1度に入ると数える。対局でそうなるには、それを1人が全部持ち、1つのターンに引き、入れ子に使い続けなければならない。乱数の対局と Greedy の対局は、そうしない。この単位では上限の式を変えていない。

容量が足りなくなる時を知らせるのは、実際の行を読む Rust のテスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity`（`engine/src/setup.rs`）である。カードの単位が、ある合法の王国を上限の外に出す行を足した日に、CI で落ちる。その時の直し方は、定数を上げること（費用は下の2つの表）、または Duration を数で持つことである。

テストは標本ではなく最悪の場合を取る。理由は上限の式の形にある。
- 記録: `pinned_bound` は 1 に、王国の種類ごとの `pins` と山の枚数の積の和を足した値である。別々の山の和なので、`Kingdom` の山の数（`PILES` の 11、10 山と災い）で最大になるのは、行のある王国の札のうち積の大きい 11 山である。テストはその 11 山で王国を作って `pinned_bound` と 1 に積の和を足した値が等しいこと、各山1つの王国の `pinned_bound` がその山の積に 1 を足した値であること（式が山ごとの和であること）を確かめる。基本の札と Potion の行、Supply の外で行のある札は、`RUNS` の `pins` と枚数で足す（今はどれも 0）。
- フレーム: `stack_bound` は、種類ごとの深さの最大に、札を使う札の山ごとの「段 × 枚数」の和を足した値である。深さは `fires` と `starts` が大きいほど深いので、表全体の最大の `fires` と `starts` で最も深い種類の深さを取り、それに札を使う札の大きい 11 山の和（置いたまま使う札は2段）を足した値は、どの王国の値も超えない。テストは、札を使う札の全部と、`fires` が最大の札と `starts` が最大の札を入れた王国を作り、準備の `stack_bound` がその値を超えないことを確かめ、両方を出力する。鎖を伸ばすランドスケープ（Way に置いた Vassal、Inheritance、Reckless）は、それぞれの最大を全部足した値を別に比べる。

今の行の値は、同じテストが最悪の王国と一緒に出力する（`cargo test -- no_legal_kingdom --nocapture`）。読み方:
- 記録: 最悪の王国は Throne Room、Vassal、Astrolabe、Caravan、Fishing Village、Merchant Ship、Outpost、Sea Witch、Tactician、Tide Pools、Wharf の 11 山で、111、余りは 256 − 111 = 145。Supply の外の行はない（0）。この値に Inheritance の分は入っていない。Inheritance があれば Estate の 14 枚が加わり、11 山で 125 になる。災いを足す札は今の札にないので、対局の王国は 10 山で、最大は 101、Inheritance があれば 115 である。
- フレーム: 札を使う札は Band of Misfits と Overlord（2段 × 10 ずつ）、Throne Room、Vassal、Royal Carriage、First Mate、King's Cache（10 ずつ）で、First Mate は同じ名前を使い続けるので1枚ごとに1段を足す。最も深い種類は手札を全部廃棄する Count で、自分の廃棄トリガーを持つ札は1枚に1つ、ほかの札は種類ごとに1つの窓を積む（`Kingdom::trash_windows`）。Way of the Mouse の脇の札が札を使う王国では、Action の札は1枚ずつ鎖の段に数えてあるので、Action の山は廃棄の窓でもほかの種類と同じ1つと数える。1枚は鎖か廃棄する手札のどちらか一方にあり、段の2フレームは窓1つのフレーム（多くて 2）を覆うので、この和も上限である。その深さに `fires` と `starts` の表の最大を当てて数えた値が `STACK_CAP` に収まることを、テスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が確かめる。この値は廃棄と獲得の項をテストが選んだ王国から取るので、すべての王国の上限ではない。同じテストは、探索で見つけた超える王国も持つ（`kernel-extensions.md`）。

本物の鎖が要る段: 段は札を使う札1枚ごとに1つで、1つの鎖に同じ物理の札は2度入らない（使用中の札は場にある）。したがって鎖の長さは、王国の札を使う札の枚数以下である。11 山がどれも札を使う札で、全部が置いたまま使う札だとしても 11 × 10 × 2 = 220 段で、これに最も深い種類の深さ（上のテストが出力する上限から鎖の段を引いた値）を足しても `STACK_CAP` に収まる。

### 1局の札の総数（`DECK_CAP` は 1024）

`DECK_CAP` は 1人の山札が持てる札の数で、1局の札の総数の上限でもある（`Zones::new` が超える対局を拒み、準備が `SetupError::Capacity` の「cards in the game」で返す）。上限は、`tools/cards/capacity.py` の `deck_bound` が `data/cards` から数える。2人の対局（`Player::COUNT`）について次を足す。

- 基本の山と初期の山札 206（Copper 60、Silver 40、Gold 30、Potion 16、Platinum 12 はデータの枚数。Estate、Duchy、Province、Colony は2人の枚数 8 で、初期の山札の Estate 6 を足す。Curse 10）。
- 王国の山: 札の枚数が多い 10 山（山の札と、`[pile].group` で結ばれた Supply の外の札を足した枚数）。山を足す札（Young Witch の bane、Ferryman）は、その 10 山の1つを使い、もう1山を足す。Divine Wind は 10 山を足す。結局、大きい 20 山と山を足す 2 つで 436（Joust と Rewards の 70、Page と Peasant の 30、20 の山が 4、16 の山が 12、14 の山が 1）。
- どの山にも結ばれない Supply の外の組の全部（Spoils 15、Horse 30、Ghost 6、Imp 13、Will-o'-Wisp 12、Wish 12、Loot 30）で 118。札が要る王国の山は数えない（結びはデータにない）。Ruins は最初の1人の後の1人ごとに 10 で、10。Shelters は初期の Estate の代わりなので足さない。
- Way of the Mouse が脇に置く 1 枚。

合計は 771 で、それ以上の対局はない（上限であって、きつい値ではない。結ばれない組の全部と Divine Wind の 10 山は、同じ王国には要らない札まで数える）。数えないのは Black Market の山で、その枚数を決める規則がない（Black Market を動かす単位が数えて足す）。1024 は 771 を 2 の冪に切り上げた値で、余りは 253 枚である。Black Market の山、データが持たない山の枚数（Cornucopia & Guilds の Rewards は、説明書がないので 1 種 10 枚と置いた）、後の拡張に備える。`capacity.py --check`（CI の `10-cards.sh`）は、`DECK_CAP` が `deck_bound` を下回ると失敗する。データが変わって上限が上がれば、定数を上げる。


幅を確かめた型（最大は 1024 の山札と、1種 255 枚）:

| 型 | 幅 | 最大 | 判定 |
|---|---|---|---|
| `Deck::len` | `u16` | 65,535 | 足りる |
| 持っている Debt（`Tokens::debt`） | `u32` | 約 43 億 | 足りる。札の指示で受け取る Debt は払わなければ積み上がる（プール 67 の Greedy は、1000 ターンで打ち切る 20,000 局で 14,930 まで持った）。符号化の行の欄は `i16` で、32,767 を超える Debt は 32,767 と書く（テスト `a_debt_past_the_row_reads_as_the_largest_number_it_holds`）。そこまでの Debt では、選べる手は変わらない |
| `Counts` の1種 | `u8` | 255 | 足りる（`Zones::new` が 255 を超える種を拒む） |
| `Counts::total` | `u16` | 16,065 | 足りる |
| `Zones::size`、観測の `size` と `deck_position` の位置 | `u16` | 65,535 | 足りる |
| 動きの山札の位置（`Look`、`DeckTop`、`DiscardFromDeck`、`PlaceKnown`） | `u8` | 255 | 札が決める上からの窓（今の札は 4 まで）。山札全体は指さない |
| `Outcome::moved`（`turn.rs`） | `u8` | 255 | 255 で止まる。エンジンは零か零でないか、または小さい枚数としてしか読まない（`turn.rs` の `o.moved + 1` は止まる足し算）。この読み方には `u8` で足りるので、広げない |
| 記録の `count`（`view.rs` の `Entry::Moved`、`Act::Moved`） | `u16` | 65,535 | 足りる。`Zones::apply` が知る `u16` の枚数（`zones::Done`）を、日記（`Journal`、`State` の外）が受け取る。1回の動きが 255 枚を超える対局は今の札でも作れる（レビューの 286 枚の王国で、1人が 260 枚を持ち、シャッフルが 260 枚を動かす）ので、`u8` にすると記録が 255 と言う。テスト `the_log_counts_a_move_of_more_than_255_cards_whole`、植え `log_count_narrowed_to_u8`。`State` の大きさは変わらない |
| 決定の枚数（Cellar の `max`、Poacher、Militia の `excess`） | `u8` | 255 | 255 で止める（`.min(u8::MAX as u16)`）。手札が 255 枚を超える決定は今の札では起きない: Militia の相手の手札は他人の手番では Council Room（と Overlord が使う Council Room）でしか増えず、最大でも約 65 枚（レビューの上限）。Cellar と Poacher は自分の手番の手札で、255 枚を超えるには 1 手番に引き続ける札が要る。255 を超えた時は、決定が選ばせる枚数が 255 で止まる（Militia なら、相手の手札が 3 枚より多く残る）。手札に上限なく加える札を足す単位で見直す。この単位では決定の枚数を広げない |
| 符号化の行の `deck_position`（`encode::DECK`） | 832 の位置 | 832 | 足りる。1局の上限 771 を 64 の倍数に切り上げた値で、512 では足りない。`capacity.py --check` は `DECK` が `deck_bound` を下回ると失敗する。`encode::check_setup` は、832 枚を超える対局を、バッチ環境（`BatchError::Setup`）と Python の `Game` の準備で拒み、`encode` は、832 枚を超える山札にエラーを返す |
| `obscheck.rs`、`selfcheck.rs` の引く回数の上限 | `u64`（ターン数 + 2 に `DECK_CAP`） | | 足りる。上限が 3 倍になるので、終わらない対局を捕まえるまでが長くなる（通る対局には影響しない） |

測った費用（マットを足す前の、`DECK_CAP` 320 の頭と 1024 の頭を交互に 7 回、Apple M4 Max、1 スレッド、中央値。load gate は各回 CLEAR）: `size_of::<State>()` は release のビルドで 9,908 から 11,316 バイト、`Observation` は 10,040 から 11,448（`speed state` の `sizes` の行）。テストのビルド（`print_sizes`）は、どちらも 2 バイト大きく、`State` は 9,910 から 11,318、`Observation` は 10,042 から 11,450 である（2 バイトの差の理由は調べていない）。増えた分はどちらのビルドでも 1,408 バイト。`speed state 32 5000 40 1` の複製は 104.3 ns から 138.9 ns（+33.2 パーセント）、`observe` は 367.1 ns から 405.6 ns（+10.5 パーセント）、複製を除いた 1 手は 638.1 ns から 645.4 ns（+1.1 パーセント）、`encode` は 1,180.2 ns から 1,186.0 ns（+0.5 パーセント）、`actor_row` は 1,706.0 ns から 1,748.1 ns（+2.5 パーセント）。`speed play 32 4000 1 1` は 1 秒に 931,413 から 915,774 決定（-1.7 パーセント）。ただし、この行は、関係のない変更でコードの分かれ方（codegen unit）が変わるだけで数パーセント動くことを、後で測った（同じ機械で、別の変更が -5.8 パーセント、`codegen-units = 1` では差なし）。-1.7 パーセントは、その揺れの中にある。複製と `observe` の増加は、大きさの分で、揺れではない。CI の大きさの `selfcheck 2000 200 1 1000` の出力は、`seconds` の行を除いて同じである。原因は、観測が山札の位置の配列（山札ごとに `DECK_CAP` バイト）をそのまま持つことと、複製が配列の全部を複製することである（プロファイルは取っていない。大きさの差 1,408 バイトからの推定）。直す案は、山札を対局ごとの上限に合わせた長さの配列（準備で決まる定数）に持つことと、位置を 2 ビットずつに詰めることである。前者は `State` の型が対局ごとに変わるので総称にするか、準備で上限別の型を選ぶ必要がある。後者は位置の読み書きが遅くなる。

### 表の形と、測った費用

記録ごとに `keeps`（記録数のビットの集合）を持つと、表の大きさが記録数の2乗で育つ。そこで次の形にした。

- `keeps` をやめ、記録ごとの2つの番号 `by` と `kept`（`u16`）にした（上の規則）。使われない `seq` を消した。記録は 10 バイト。
- 生きている記録と使用中の記録は、表の外の2つのビット集合（`InPlay::live`、`busy`）にした。空きを探す、場の札を数える、クリーンアップで残す札を選ぶ時は、表を全部なめずに、生きている記録のビットだけをたどる。
- `HostSet`（保留効果のホスト、クリーンアップの引数）は `IN_PLAY_CAP` ビット（256 ビット、32 バイト）。バイトの配列のままなので、`Listener` に整列を足さない。
- `PlayRef` は番号と世代の1バイトずつである。記録は 256 件なので番号は1バイトに収まり、`IN_PLAY_CAP` がそれを超えるとコンパイルが通らない（`zones.rs` の確認）。最大のフレームは取っ手を2つ持つので、番号を2バイトにするとフレームが 12 バイトを超える。`Inline` の長さは `u16`（フレームの積みが 255 を超えるため）。

`docs/design/speed.md` の手順で測った。値は 5 回の中央値、括弧は最小から最大。測った場所は2つある。値は、容量を決めた時点の木での測定で、その後に `State` は増えた（今の大きさは「サイズの測り方」）。

1. 容量を決める測定（各回の前に負荷のゲート。30 回とも、ほかの処理は約 1 から 3 コア、`THREADS=12`。main と 512 は交互に、256 はその後に続けて測った）。
2. 256 に決めた後の、この木での測り直し。`speed state 31 5000 40 <種>` と `speed play 31 6000 1 <種>` を、main と 256 の形で交互に、種 1 から 5 で動かした。各回の前に負荷のゲートを動かし、20 回とも CLEAR だった。ほかの処理は 4 から 11 コア（`THREADS=4` から 11）、1 分の load average は 12.7 から 16.8 と、1. より機械が混んでいた。

| 形 | `State` バイト | 複製 ns | `step`（複製を除く）ns | `observe` ns | 1 スレッドの対局 局/秒 |
|---|---:|---:|---:|---:|---:|
| 2.（この木）main | 5,734 | 60.4（58.2 から 63.1） | 703.0（655.1 から 735.8） | 250.0（241.5 から 254.4） | 2,058.5（1,653.6 から 2,161.0） |
| 2.（この木）256 記録、256 フレーム | 10,420 | 116.9（112.5 から 124.4） | 664.0（636.0 から 704.4） | 364.6（350.0 から 365.4） | 2,163.4（1,687.1 から 2,195.3） |
| 1. main（64 記録、96 フレーム） | 5,734 | 55.6（55.2 から 56.7） | 655.5（645.7 から 678.0） | 233.3（230.0 から 233.8） | 2,258.8（2,244.1 から 2,308.6） |
| 1. 256 記録、256 フレーム | 10,420 | 116.3（113.1 から 118.7） | 630.9（617.1 から 651.4） | 349.4（348.1 から 350.8） | 2,345.1（2,315.2 から 2,355.7） |
| 1. 512 記録、512 フレーム（天井に合わせた形、選ばなかった） | 17,652 | 322.3（318.4 から 325.8） | 653.4（634.2 から 662.8） | 624.2（619.2 から 626.2） | 2,297.6（2,276.3 から 2,346.4） |

2. の値は 1. と、複製で範囲が重なる（116.9 と 113.1 から 118.7）。`observe` は 1. の範囲より 4% 高いが、同じ回の main も 7% 高く（250.0 と 233.3）、比は 1.50 から 1.46 になった。混んだ機械の揺れと読む。決定の表と食い違う値はない。

- 対局と `step` は変わらない（範囲が重なる）。乱数の対局は状態を複製せず、`step` が触るのは使っているフレームと生きている記録だけだからと読む。1 スレッドの対局の限りは合法の選択の数え上げである（`docs/design/speed.md` の標本）。
- 256 の複製は main の 2.1 倍（1. の値。この木では 1.9 倍）で、大きさは 1.8 倍である。複製のたびに `step` を1回進める探索では、1手が 711 ns から 747 ns になる（約 1.05 倍）。`Observation` は覆った `State` を持つので、`observe` は 1.5 倍になった。バッチの行（`actor_row`）は観測の構造体を作らず、変わらない。
- 記録もフレームも 512 にする費用: 複製は main の 5.8 倍（256 の 2.8 倍）で、大きさの 3.1 倍より速く育つ。バイトあたりでも遅い（5,734 バイトで 1 ns に 103 バイト、17,652 バイトで 55 バイト）。理由は調べていない。探索の1手は 976 ns（約 1.37 倍）、`observe` は 2.7 倍になる。`IN_PLAY_CAP` を天井に合わせない理由である。

### フレームの積みの大きさと、測った費用

`STACK_CAP` を 256、384、512 にした3つの形と、512 で使っているフレームだけを写す2つの形を、12 回、順を回しながら交互に測った（1 スレッド、release、Apple M4 Max。機械は共有で、1 分の load average は 16 から 29）。どの形も同じ王国と同じ局を動かす（測る時だけ、準備の上限を 256 に固定した）。`speed state 33 1200 40 <種>`、`speed play 33 2500 1 <種>`、`speed play 0 2500 1 <種>`。複製と `observe` は中央値（最小から最大）、比は同じ回の 256 に対する比の中央値。

| 形 | `State` バイト | 複製 ns | `clone_from` ns | `observe` ns | `step` の比 | `actor_row` の比 | 局/秒の比、33 枚 | 局/秒の比、プール 0 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 12,066 | 246（215 から 263） | | 600（523 から 660） | 1 | 1 | 1 | 1 |
| 384 | 13,986 | 287（223 から 328） | | 662（564 から 748） | 0.97 | 1.02 | 0.995 | 0.993 |
| 512 | 15,906 | 318（283 から 358） | | 733（660 から 813） | 0.98 | 1.05 | 0.998 | 0.985 |
| 512 と `clone_from`（選んだ） | 15,906 | 292（245 から 372） | 130（117 から 150） | 723（638 から 810） | 1.00 | 1.05 | 1.001 | 0.997 |
| 512、`MaybeUninit`（`unsafe`、選ばなかった） | 15,906 | 282（246 から 305） | 115（110 から 129） | 700（608 から 776） | 0.99 | 1.06 | 1.003 | 0.992 |

- 800 フレームの形（測った木の `State` は 19,168 バイト）と、段の数だけを変えた形を、上の表より後のコードで交互に測った（`speed state 33 200 40 <種>` を種 1 から 7 で1回ずつ。比は同じ種の比の中央値、括弧は最小から最大。機械は共有で、1 分の load average は約 15）:

  | 段 | `State` バイト | 複製 | `clone_from` | `observe` | `actor_row` |
  |---|---:|---:|---:|---:|---:|
  | 800 | 19,168 | 1 | 1 | 1 | 1 |
  | 512 | 15,760 | 0.82（0.64 から 0.93） | 1.06（0.98 から 1.10） | 0.86（0.77 から 0.91） | 0.93（0.86 から 0.97） |
  | 256 | 12,688 | 0.59（0.49 から 0.68） | 1.04（0.91 から 1.23） | 0.68（0.62 から 0.84） | 0.89（0.73 から 1.00） |
  | 96 | 10,768 | 0.48（0.43 から 0.70） | 1.06（0.76 から 1.37） | 0.67（0.51 から 0.91） | 0.86（0.62 から 1.12） |

  800 でない3つの形は、`Me` が7バイトの時のもので、`Listener` の表が 48 バイト大きい。段を減らしても `clone_from` は速くならない。使っている段だけを写すからである。
- 対局は遅くならない。局/秒は1回ごとに 0.7 から 1.2 倍まで揺れるので、命令の数とサイクルの数（`/usr/bin/time -l`）でも比べた。512 は 256 に対して、命令が 1.0002 倍と 1.0003 倍、サイクルが 1.006 倍と 1.000 倍（33 枚とプール 0）である。対局は状態を複製せず、使っているフレームにだけ触る。
- 高くなるのは、`State` を丸ごと写す所である。複製は 1.33 倍、`observe` は 1.20 倍（`Observation` は覆った `State` を持つ）、学習の行（`actor_row`）は 1.05 倍、自己検査は命令で 1.01 倍、観測の確かめは 1.09 倍である。複製の値は、同じコードで複製する2つの形（512 と、512 と `clone_from`）の間でも 318 と 292 で違う。これは揺れの大きさである。
- `b.clone_from(&a)` は `b = a` と同じ値にし、フレームの積みは、どちらかの状態が使っている所だけを書く。512 で 130 ns と、256 の丸ごとの複製（246 ns）の約半分である。探索のように同じ場所に何度も写す呼び出し側が使う（`engine/examples/caller.rs` の `child`）。`State` は `Copy` のままで、`unsafe` はない。使っていないフレームは既定の値のままなので、derive の等しさも変わらない（テスト `clone_from_makes_the_target_equal_whatever_it_held`）。
- 新しい場所に作る `clone()` は、`let b = a;` と同じ丸ごとの複製である。使っていない所を既定の値で埋める形は、200 の位置で1回ずつ続けて動かした予備の測定で 409 ns と、丸ごとの複製の 273 ns より遅かった。`MaybeUninit` で埋めない形は 282 ns で、丸ごとの複製との差は揺れの中にあり、クレート全体の `forbid(unsafe_code)` を外す理由にならない。

複製をさらに安くする道（作っていない）:

1. 王国ごとの容量: `State` を段の数で型に分け（例えば 256 と 800）、準備が王国の上限で選ぶ。丸ごとの複製は約 0.6 倍、`observe` は約 0.7 倍になる（上の表の 256）。`clone_from` で写す呼び出し側には効かない。型の引数が、`State` を受け取る関数の全部と Python の層に広がる。
2. 後の効果が同じ Duration を数で持つ: 記録は減るが、使用中の鎖は残り、フレームの積みは減らない。

### カードの単位が守ること

1. `RUNS` に行を足す。`pins` は、後の効果を登録するか、場に残す項目を登録するか、札を使うか、別の札として振る舞うなら 1、どれでもなければ 0。別の種類の札の使用中に札を使う（反応として手札から自分を使う、得た時に札を使う）なら、使われる札の分を 1 足す。`plan`、`cont`、`fires`、`starts`、`in_place` は今までどおり。
2. 後の効果が自分の記録を読むなら、その記録をホストとして登録する（`Pending::add` の `host`）。ホストでない後の効果の中の取っ手は、数に落ちれば古くなる。
3. 札を使う札は `Step::Play` の `by` で、使い直す札は `keep` で、使った札と組を作る。1つの記録が2枚を使い直す札を足すなら、`Played::kept` を広げる（`keep` が止まる）。
4. 1段のフレームが 1 を超える札（使った後に手順を残す札）を足すなら、`card_players` と `stack_bound_of` を直す。

### 容量を上げ直す時と、それを見つけるテスト

「X になったら見直す」の X は、どれもテストが見つける。
- カードの単位が `RUNS` に行を足し、ある合法の王国が記録かフレームの上限を超える: テスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が CI で落ちる。直し方は、超えた定数（`IN_PLAY_CAP` か `STACK_CAP`）を上げること、または Duration を数で持つことである。大きさの予算（`lib.rs` の `print_sizes` の 19,942 バイト）もその時に直す。
- 上限の式が変わる（1段のフレームが増える、`pins` が 1 を超える種類、もっと深い種類）: 同じテストが、式を通した最悪の王国で落ちる。今日の札（Royal Carriage を含む）と次の単位の形の行（Duration、`pins` 1）の 11 山の王国は、テスト `every_kingdom_of_today_s_cards_and_the_next_units_rows_fits` が比べる（記録 111、フレーム 76）。
- データが変わる（新しい拡張、枚数の訂正）: CI の `ci/checks/10-cards.sh` が `capacity.py --check` を動かし、`setup.rs` の `WORST` と `BEYOND`（天井を数えるテスト `the_ceiling_of_the_conservative_rule_is_what_capacity_py_reports` が使う表）がデータから数えた値と違えば失敗する。フレームの天井は `STACK_CAP` と比べる。記録の天井は `IN_PLAY_CAP` と比べない（256 では必ず天井が上になるため）。
- 1局の札の総数が `DECK_CAP` を超える王国: 準備が拒む（`SetupError::Capacity`）。`DECK_CAP` は全部の拡張の上限 771 より大きい（上の節）。符号化の行は 832 枚までで、`encode::check_setup` が超える対局を拒む（下の「符号化の行の単位」）。
- 保守的な規則より強い規則（効果を読んで `pins` を決める）に替えれば天井は下がるが、その時は天井のテストと `capacity.py` を替える。

### 確かめたこと

- 表を全部埋めるテスト（`enter_play_settles_a_record_or_refuses_when_every_record_is_pinned` など）は、Supply の数を足して `IN_PLAY_CAP`（256）の記録を埋める。

## 容量の表（F4、B4）

どの行も上限での扱いを決めた。「準備で拒否」は、`Kingdom::start` か `from_names` が `SetupError` を返すという意味で、式は `setup.rs` が持つ。

| 容量 | 値 | 上限での扱い |
|---|---:|---|
| 区画に入る種類 `MAX_KINDS` | 63 | 準備で拒否。Boon、Hex、State、ランドスケープは数えない。山札の位置は種類を 6 ビットで持ち、種類 63 を両方が見た値を不明の印にしたので、63 まで。`Slot::new` が 63 以上を拒むので、63 以上の `Slot` はなく、その位置も作れない（テスト `a_cell_cannot_be_built_for_a_slot_at_or_above_the_kind_limit`）。テスト `deck_cell_never_reads_as_unknown` が、全部の種類と「見た」の値で、分かった位置が不明の印にならないことを確かめる。 |
| 1種類の枚数 | 255 | ルールから。2人戦で最も多い Copper でも 60 枚。`Zones::new` が 255 を超える種類を拒み、移動は枚数を保つので、どの区画も超えない（テスト `zones_new_refuses_more_cards_than_a_deck_holds_or_255_of_one_kind`）。 |
| 王国の山 `Kingdom::piles` | 11 | 準備で拒否。王国 10 と bane 1。 |
| ランドスケープ | 6 | 準備で拒否。 |
| Trait `Kingdom::traits`、`Landscapes::traits` | 2 | 準備で拒否（`Kingdom::with_trait` の `SetupError::Capacity`）。 |
| Supply の山 | 24 | 準備で拒否。 |
| 何種類かの札の山の札 `Column` | 16 | ルールから。分割された山は 10 枚、2人戦の Castle は 8 枚で、戻る札は山から出た札なので超えない。 |
| 1つの決定の手 `Legal::MAX` | 128 | ルールから。63 種類 + ランドスケープ 6 + モード 8 + Stop = 78。Wishing Well の名前は、そのゲームにある種類（`MAX_KINDS` の 63 まで）から選ぶので収まる。ゲームにない札まで名指す決定はない。 |
| フレームの積み `STACK_CAP` | 800 | `Steps::flush` が積む前に実行時に確かめ、超えればこの行を名指しして止まる。準備の `stack_bound` は、ループが積むフレームから種類ごとに導く（`setup.rs` の `stack_bound_of`）: 使用の下の 2（財宝なら 3）、使用が開く窓と `Playing`、窓が源を解決する時の窓自身と源のフレーム（王国の種類の `fires` の最大）、フックと続きのフレーム（`RUNS` の `plan` と `cont`）、廃棄に働くもの（Tomb、Rats など。`on_trash`）のある王国では、一度に廃棄する札の窓（`trashes`。下の「Tomb と Pooka の単位」）、獲得した札自身のトリガーか、獲得のたびに働く効果のある王国では、獲得の窓の上のフレーム（`on_gain`。後の方は種類の和で、窓ごとの `Marks` を含む）。別の札を使う種類（`Impl::plays_cards`）の札1枚ごとに1段を足す。Throne Room と Vassal は、自分が始めた使用の下に `Resolved` しか残さないからである。基本セットで最も深い王国は 8 + 20 = 28 で、`STACK_CAP` より小さい（テスト `no_kingdom_of_the_base_set_is_refused_for_a_bound`）。512 は、全部の拡張の最悪の王国を保守的な規則で数えた天井 478（Count の手札の廃棄を含まない。「場の記録の容量」の節）も持てる。今の受け入れる札には足りない王国もある（`kernel-extensions.md`）。足りなくなる時はテスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が知らせる（「場の記録の容量」の節）。測った値は「基本セットの単位で確かめたこと」にある。試金石の第1群の単位で、使用の外のもう1つの深い所として、ターンの始めの窓が保留効果を解決する所（Action の決定、`SetPhase`、窓、効果のフレーム。`RUNS` の `starts`、Caravan の引きとシャッフルで 2）を足した。3 + 2 = 5 は財宝の使用の 5 と等しく、上限を決めない。 |
| 選んだモードを覚える効果 `ANSWERS_CAP` | 8 | 9つ目の効果は覚えない。その効果の後の問いで `answered` が 0 になるだけで、対局は変わらない。場所を使うのは、モードを1つ選んだ後も札の段が残っている効果だけで、2つ目が要るのは、その効果の途中で別の効果がモードを尋ねる時である。受け入れた全部の札の無作為の 60,000 局では、同時に1つまでだった。 |
| 窓の使用済み `STAYING_CAP` | 16 + 8 ビット | 手札と場の札は、選んだ後もその場所に残るトリガー（`Live::stays`）を持つ種類ごとに1ビットで、番号はその種類だけを `Slot` の順に数えたもの（`KindTable::staying_place`）である。準備の `staying_bound` がその種類を数え、16 を超える王国を拒む。今の札では Moat と Watchtower だけなので、断る王国はない（テスト `each_kind_whose_trigger_stays_has_a_place_of_its_own`）。ランドスケープは番号ごとで、溢れない。酒場の札と保留効果は印を使わない（マットの枚数と項目の数で消える）。 |
| 1つのフレーム `FRAME_MAX` | 12 バイト | コンパイル時の確認。エンジンのフレームは tag の1バイトと 11 バイト（最大は `Marks`）、札のフレームはその tag の後の 11 バイトに、札の tag の1バイトと、札の `enum Frame` の 10 バイトまでを持つ（最大は Hunter と Populate の 9）。`Me` は 5 バイトなので、`Me` を持つ中断は、ほかに 5 バイトまで（variant が2つ以上ならその tag を含む）持てる。札が何枚になっても 12 バイトを保つために、`Frame` は札を 256 枚ずつの組に分けて持つ（`Engine`、`Cards0`、`Cards1`、…）。`Frame` の tag がエンジンか札のどの組かを、組の tag がどの札かを示すので、どちらも 1 バイトで足りる。札の組は、`data/cards/ids.txt` の番号を 256 で割った商である。番号は変わらないので、組はファイルの並びにも、ほかの札が中断を持つかどうかにもよらない。組の数は `build.rs` が番号から決める。組を名指すのは `build.rs` が書く `of_frame!` だけで、ほかのコードは `Frame::card` で札を聞く。1,025 枚の作り物の札でも 12 バイトのままであることを、`build.rs` の同じ関数が書いた型で、テスト `a_frame_keeps_its_size_for_more_cards_than_there_are` が確かめる。tag の値は、状態の外のどこにも出ない（対局の記録は選択だけを、行の符号化は観測だけを持つ）。札のファイルが 256 を超えるので、`Impl` は 2 バイトである。 |
| 1つのフックの手順 `Steps` | 上限なし | 32 個まで状態の外の固定の場所に、それを超えるとヒープに移る（`STEPS_INLINE`）。複製されない。テスト `plan_runs_in_written_order` が 35 個で順を確かめる。本当の上限は上のフレームの積み。 |
| 保留効果 `PENDING_CAP` | 24 | 同じ値（プレイヤー、タイミング、`Policy`、フレーム）は1項目にまとめ、数を数える（`u16`）。`later` のフレームは大きさ 0 とコンパイル時に確かめる。準備の `pending_bound` は、王国の種類の `later` の変種の数（`frames!` が数える `Impl::later_frames`）にプレイヤーの数を掛ける。基本セットで `later` を持つのは Merchant だけで、Merchant のある王国では 2、ない王国では 0。試金石の第1群の単位で、Caravan の `later` が 1 つ加わった。場に残すだけの項目は、どのカードが登録しても（プレイヤー、ターンの始め、次のターン、フレームなし）の同じ値なので、プレイヤーごとに1項目にまとまり、それを登録する種類（`RUNS` の `holds`、Outpost）のある王国ではプレイヤーの数だけ足す。Merchant、Caravan、Outpost のある王国で 6。Druid のある王国では、The River's Gift の `later` が 1 つ加わる。State と Hex は保留効果を持たない。ランドスケープの Tomb は保留効果を持たない。 |
| 出来事のたびに働く保留効果 `EACH_TIME_CAP` | 1人の窓に 11 | 準備の `each_time_bound` は、王国の種類の `each` の変種の数（`Impl::each_frames`）を数え、超える王国を拒む。窓の下の `Marks` が、その窓のプレイヤーの窓に並ぶ項目ごとに1バイトを持つ（フレームの 11 バイト）。1つの変種の2人の項目は別々の人の窓に並ぶので（`Listener::acts_for`）、プレイヤーの数を掛けない。Haggler、Hoard、Collection が全部ある王国で 3。1バイトの数は 255 までで、超える出来事では panic する。そこに届く王国は見つかっていない（推定）。 |
| 場に残す理由 `Played::keeps` | 256 ビット（`IN_PLAY_CAP`） | 溢れない。場の記録の集合なので、場の記録 256 と同じだけ持てる。何枚の Royal Carriage が同じ札を使い直しても入る。 |
| 予約された追加ターン `ExtraTurns::queue` | 4 項目 | 下の「追加ターンの列」。満杯なら `dropped` に数え、そのターンは取らない。panic しない。項目は数を持たない（2023 年のエラッタの回）。 |
| 山札の位置 `DECK_CAP` | 1024 | 準備で、対局の総枚数がこれを超えたら拒否（`Zones::new` が `None` を返す）。1人の山札は総枚数を超えない。上限の山札に札を入れる移動は何もしない（テスト `a_full_deck_refuses_every_move_into_it`）。準備が受け入れる王国の総枚数は最大 270 と測った（基本の山 150、初期の山札 20、王国の山 100。基本セットの単位の自己検査の `cards_in_game=270`）。M1 の全部のカードの最大は `capacity.py` の `deck_bound` が数える（771、上の節）。 |
| 場の記録 `IN_PLAY_CAP` | 256 | 準備の `pinned_bound` は、使用中の1枚の 1 に、種類ごとの `pins`（`RUNS` の列）と山の枚数の積を足す。記録が区別を要るのは、使用中、別の札として振る舞う、保留効果のホスト、ホストか使用中の札を直接使った札のどれかの間だけで（`Zones::pinned`、下の「場の記録の容量」の節）、固定された記録はどれも1枚の札なので、`pins` は 0 か 1。Caravan と Outpost はホストである間、Throne Room、Vassal、Band of Misfits は使用中か、ホストを使って残る間、自分だけを固定する（1）。使用中の記録は入れ子の使用の1本の鎖で、`pins` が 0 の札は札を使わないので、鎖にはその一番内側の1枚だけが入り、最初の 1 に入る。受け入れる札の 11 山で最も大きい王国は 111（`no_legal_kingdom_of_the_accepted_cards_passes_a_capacity`）。札を使う札と Duration の形の行（`pins` 1）を足した 11 山の王国はどれも 111 以下（`every_kingdom_of_today_s_cards_and_the_next_units_rows_fits`）。上限では、もう区別の要らない記録を数に落とす。落とせる記録がなければ、`enter_play` は何もせず `None` を返す（テスト `enter_play_settles_a_record_or_refuses_when_every_record_is_pinned`、`a_player_and_its_card_settle_once_neither_is_busy_or_a_host`）。準備の上限は `IN_PLAY_CAP` 以下なので、固定された記録は入る札を除いて `IN_PLAY_CAP` − 1 以下で、記録が全部生きていても、どれかを数に落とせる。決定から使う Action はいつも場に出る（テスト `an_action_played_from_the_decision_always_finds_an_in_play_record`）。256 は、全部の拡張の最悪の王国を保守的な規則で数えた天井 471 の下で、今の札の最悪の王国の 111 の上である。足りなくなる時はテスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が知らせる（「場の記録の容量」の節）。 |
| 長く脇に置く記録 | 4 | ルールから。Mouse の札 1 と Inheritance（1人1回）2。満杯なら `Move::Inherit` は何もしない（テスト `inherit_refuses_when_the_kept_aside_records_are_full`）。 |
| Inheritance の Estate の使用の鎖 | 準備で拒否 | Inheritance のある王国では、`stack_bound` が、脇の札になりうる札（王国の Command でも Duration でもない 4 コイン以下の Action）か Way の札が札を使う時は Estate 14 枚（山 8 と初期の 3 ずつ）の1枚ごとに3段、そうでなければ2段を足し、`pinned_bound` は前の場合に 14 を足す（`Kingdom::heir_levels`）。11 山の最も深い王国で 67 が 109、Way に Vassal を置くと 289 で、どちらも `STACK_CAP` に収まる（下の「Inheritance の単位」）。 |
| 使用ごとの脇の群 `GROUPS_CAP` | 120 | 準備の `groups_bound` が、Archive、Gear、Crypt のある王国で導く。1つの使用が1つの群を残す。場の札 10 枚は、手札から1回、Throne Room で2回、King's Court で3回使われ、Royal Carriage 10 枚が1回ずつ使い直し、Reckless は1種類の回数を2倍にする。Crypt は Action でないので1回である。最も悪い王国は King's Court、Royal Carriage、Gear、Archive、Crypt に Gear か Archive の Reckless で、10 × 3 × 2 + 10 × 3 + 10 + 10 × 2 = 120。Band of Misfits、Overlord、Inheritance、Way of the Mouse は Duration を使えない。この上限で断る王国はない（テスト `group_bounds_and_the_worst_kingdom`）。 |
| 待つ効果の脇の札 `WAITING_CAP` | 387 | 準備の `waiting_bound` が導く。1回の使用が一度に待たせる札は、Haven が 1、Gear が 2、Archive が 2（使っている間の1組だけ 3）で、使用の数は上の行と同じに数える。Crypt は対局の Duration でない財宝の全部を待たせうる。和は対局の札の数で止める。見つかっている最も多い王国は、King's Court、Gear（Reckless）、Archive、Crypt、Young Witch（Bane は Pixie）、Bandit Camp（Spoils の山）、Philosopher's Stone（Potion の山）、Pooka、Supplies、Rats に Shelters と Colony を入れた 387 枚である。387 は探索（テスト `a_search_finds_no_kingdom_past_the_waiting_cap`）が見つけた最大で、証明ではない。これを超える王国は準備が断る。満杯の列への移動は何もしない。 |
| 表向きの脇の群 | 数で持つ | 溢れない。1人に同時に開く群は1つという仮定（M1 の Library、Bandit、War、Famine）。 |
| このターンの使用の数 `Turn::played` | 255 で止まる | 読む側は「初めての使用か」だけを見るので、止まっても答えは変わらない。 |
| `PlayRef::gen`、`InPlay::next_seq` | `u8` で巡回 | panic しない。1つの記録が 256 回使い回されると、古い参照が一致しうる。後の作業。 |

追加ターンの列。M1 で追加ターンを与えるのは Outpost と Possession だけである。1ターンに得た追加ターンは、ターンが終わった時に、Outpost のターン、Possession のターンの順で列の最後に入る。2023 年のエラッタの後は、1ターンに得る追加ターンは種類ごとに1つで、項目は数を持たない。取る時は、直前のターンのプレイヤーの項目を予約された順に、次に相手の項目を見て、3回続けてのターンになる Outpost のターンと、2回続けての追加ターンになる Possession のターンを外して次に進む。この手順を、2人、各ターンに Outpost を 0 回から 2 回使い、Possession を使うか使わないか、という型にして、エンジンの `ExtraTurns` そのものを動かしながら、たどり着く「ターンとターンの間」を幅優先で全部調べる単体テストを書いた（`turn.rs` の `the_queue_takes_the_turn_the_page_s_rule_takes`。状態は有限なので、ターンの数で切らない）。最も長い列は 3 項目で、容量の 4 に届かず、`dropped` は 0 である。前の版の型（Possession を 0 から 4 回、30 ターンまで）も最長 3 だった。型に入れていないこと（後の拡張の追加ターン、ゲームの終わり、3人以上）は調べていない。

B が上限に届かせた最小の状態が、今どうなるか。

- 保留効果 25 個（10 枚の Caravan を 10 枚の Throne Room で2回ずつ、5 枚の Band of Misfits が Supply の Caravan を使う。後の5枚は、現行の文面では起きない。2025 年 2 月のエラッタのページによる。旧い文面の見積りとして残す）: 25 個は全部同じ値なので、数 25 の1項目になる設計である。同じ値の Caravan の項目がまとまることは、試金石の第1群の単位で動かした（テスト `two_caravans_draw_two_cards_next_turn_one_at_a_time`、`throne_room_on_caravan_stays_with_it_and_draws_two_next_turn`）。
- 追加ターン（Possession を Throne Room で重ねる）: 2023 年のエラッタで、重ねても Possession のターンは1つである。別のターンに予約されたものは、直前のターンのプレイヤーのものから行う（`ExtraTurns::take`、[turn-structure.md](../rules/turn-structure.md) の手順 1.2）。Q-0011 でユーザーは、2つの wiki のページの決まりのままでよいと答えた。予約された順との違いの最小の例は Q-0011 にある。
- 山札の上の既知の札 17 枚（Bureaucrat を 17 回、引かずに）: 山札の位置の列に 17 個の分かった位置が積まれる設計である。列は総枚数まで持てる。
- 手放せない場の記録: `pinned_bound` は種類ごとの `pins` の和である（容量の表の場の記録の行）。今の行の最悪の王国で 111 である（「決めた容量: 256 と 256」）。

種類の上限を上げる費用。`Counts` は1種類につき1バイトで、状態には 23 個ある（プレイヤーごとに 9 個、Supply、廃棄置き場、場の数の部分 2 個、`Turn::played`）。上限を 63 から 127 にすると、`Counts` で約 1,470 バイト、`KindTable` で約 190 バイト増え、山札の位置は 1 バイトに収まらなくなる（計算、測っていない）。

## ルールの仮定の表

核の型かターンの構造に効くものだけを並べる。確認はルールブックの文字起こしを読んだもの。

| # | 仮定 | 結果 | 出典 | 設計への影響 |
|---|---|---|---|---|
| 1 | 手札の枚数、捨て札の一番上、場、廃棄置き場は公開。脇は原則として公開。自分の山札は数えられる | 確認。案 B は捨て札の一番上を持たず、Clean-up の捨て札を全部隠すとしていた | Dominion2nd p.9 | `Own::discard_top` を足した。Clean-up 後の一番上は Q-0004 |
| 2 | 足りない時は捨て札をシャッフルして下に置いてから行う | 確認。「1枚ずつ取り、空でシャッフルしても同じ」は、見る、公開、捨てる、廃棄で誤りになる | Dominion2nd p.8 | 山札から取る動詞全部で、残りの位置を先に固定し、シャッフルした札をその下に置く |
| 3 | 「見る」は元の場所に戻す。脇は表向き | 確認。案 B は Sentry の2枚を脇に置いていた | Dominion2nd p.8 | Sentry は山札の上の既知の位置にした |
| 4 | 1人に同時に起きることは本人が順を選ぶ。別の人には手番の人から | 確認 | Dominion2nd p.9、Dominion-Adventures-Rules p.8 | `Window` のまま |
| 5 | Reaction は1枚ずつ使う。同じ Reaction を再び出せるか | 前半は確認。後半はルールブックに見つからず、Q-0005 でユーザーが今の決まりのままでよいと答えた | Dominion2nd p.6 | Q-0005。`Window::used` を集合にした |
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
| 32 | Buy フェイズの始めに効く State は、最初の財宝より前に効く | 確認 | Dominion-Nocturne-Rules p.10、Dominion2nd p.5 | `BuyPhaseStart` の窓を Action フェイズの終わりに開く |
| 33 | The River's Gift の1枚は、Clean-up で次の手札を引いた後に引く | 確認 | Dominion-Nocturne-Rules p.11 | `TurnEnd` の窓を、引いた後、保留効果が消える前に開く |
| 34 | 酒場の札は、同じ時点に何枚でも呼べる | 確認 | Dominion-Adventures-Rules p.5 | 酒場の源に使用済みの印を付けない |
| 35 | Trait が指示を2回たどる時、Way を使ったなら Way は2回たどらない | 確認 | DomPlunder p.8 | `TraitRule::follow` は札の指示だけに効く |
| 36 | 何枚かを一度に廃棄する時は、全部を先に動かし、起きることを後で解決する | 確認 | Dominion-Rules-DarkAges p.3、p.6 | 一括の廃棄の後、札ごとに廃棄の窓を開く。札自身のトリガーは、札をまたいで順を選べる |
| 37 | 何枚かを一度に捨てる時と Clean-up で、どの札を上にするか | 確認。ルールブックはプレイヤーに任せ、手札を場の札の下に隠してよいとする。統括の裁定（偶然）と食い違う | Dominion2nd p.5、p.7 | 裁定に従い、捨てた札から `Chance` で選ぶ。Q-0004、Q-0009 |
| 38 | 捨て札の順番は保たなくてよく、一番上だけが公開 | 確認 | Dominion2nd p.9 | 探した後の一番上は残る。最後の1枚が離れた時は `Chance`（Q-0004） |
| 39 | Outpost と Possession を同じターンに使うと Outpost のターンが先。別のターンに予約されたものの間の順 | 前半は確認。後半はルールブックに見つからず、Q-0011 でユーザーが、直前のターンのプレイヤーのものから行う2つの wiki のページの決まりのままでよいと答えた（2026-12-17） | Dominion-Alchemy-Rules p.5 | `ExtraTurns` の列。Q-0011 |
| 40 | 2面の State は1枚で、面を変える。Deluded と Envious は効いた時に返す。Miserable は終わりに 2 点、Twice Miserable は 4 点を失う | 確認 | Dominion-Nocturne-Rules p.3、p.10、p.11 | `take_state` が裏の面を外す。`return_state`。State の `SCORE` |
| 41 | 3つの Boon は、そのターンの Clean-up まで受けた人の前に残る | 確認 | Dominion-Nocturne-Rules p.3 | `Behavior::KEEP_UNTIL_CLEANUP` |

まとめると、41 項目の多くは、ルールブックの文字起こしかユーザーが提供したページで確かめた。案の仮定と食い違い設計を変えたのは 1、3、9、10、13、17、21、22 で、設計を変えて確かめたのは 2、32、33、34 である。37 はルールブックが統括の裁定と食い違い、裁定に従った。一部だけ確かめられ、残りを答えかページで決めたのは 5、23、26、39 で、[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0005、Q-0007、Q-0008、Q-0011 に答えとともに書いた。

カードの単位で決める細部（ここでは決めない）: 2025 年のルールで、持続カードか、それを再使用した札がターンの終わりに場にない時に、使用時効果を失うこと（2025 年 2 月のエラッタのページ。持続カードを使う札を重ねた時の、再使用した分だけを失うことを含む。ページから読んだことで、作っていない）。Vassal で使う札がシャッフルで動いた場合。Sentry の2枚の捨ては1枚ずつの捨てで、それぞれ公開になる（何枚かを一度に捨てる扱いにするかは Q-0009 の答えで決める）。Cursed Gold 以外の財宝の自動の可否。

## 書いたカード（77 枚）

`engine/src/cards/` のカードは、M1 の 77 枚と、後の単位が足したものである。カードを書く人が書く形で、実際の止まった位置と手順を使い、足りない操作の代わりの置き物はない（`grep -rn 'GAP\|todo!' engine/src/cards/` は何も出さない）。準備が受け入れる種類は `setup.rs` の `RUNS` が決める。効果は書く前にルールブックの文字起こしと照らし、説明は私たちの言葉で書いた。

振る舞いのテストの限り（`grep -c '#\[test\]' engine/src/cards/*/*.rs`）: 77 のファイルのうち 47 にテストがあり（合わせて 389 個）、30 にない。ないのは、基本の6枚（Copper、Gold、Estate、Duchy、Province、Curse。基本セットの対局が動かす）と、Nocturne の 24（Boon の 12 枚、Hex の 10 枚、State の 2 枚）である。Boon のテストは、どれも Druid を通して受けるので `druid.rs` に、Hex と State のテストは、どれも Werewolf を通して受けるので `werewolf.rs` にある。`fear.rs` と `locusts.rs` のテスト 1 個ずつは、札を選ぶ答えが読む種別とコストだけを確かめる。

新しい手順か読み取りが要ったもの。

- Potion: `add_potions`。
- The Field's Gift、The Forest's Gift、The River's Gift: `KEEP_UNTIL_CLEANUP`。The River's Gift はさらに `TurnEnd` の窓の保留効果で、Boon の番号で名前を持つ。
- The Sky's Gift: 「してよい」を `Option<モード>` で聞き、その後に集合を選ぶ。3枚捨てた時だけ Gold。
- The Sun's Gift: 山札の上の分かった位置から選ぶ集合（`Loc::DeckTop`）、一括の捨て、`place_known` で1つずつ順を決める。
- Will-o'-Wisp: `reveal_in_place` と `top_to_hand`。
- Bad Omens: `discard_to_deck_shown` と `reveal_discard`。
- Famine: `discard_aside_of` と `shuffle_aside_into_deck`。
- Delusion、Envy、Misery と2枚の State: `Live::Held`、`return_state`、裏の面を外す `take_state`、State の `SCORE`。
- Silver と Gold: `Flag::EnviousTreasure` を読む。

## 後の作業（記録だけ）

直さず、後の単位で扱うもの。

- 待てるもの: Ruins、Knights、Loot のような混ぜた非 Supply の山を引く `Chance` の形（公開の API に効く）。Divine Wind の途中で増える種類。`Autoplay` の「最後に出す」の順。サイトのログからの再生の埋め戻し。種類の順を `CardId` で決めること。ゲームにない札まで名指す決定と `Legal::MAX`。`PlayRef::gen` と `next_seq` の幅。タイミングごとのトリガーの印と、`selected` と `possessed_trash` を1つにして 126 バイト減らすこと。観測とサンプリングを見る側の決定点で定義すると、公開の文書に書くこと。
- Possession の所有者に見えるもの（B の指摘）: 「所有者は所有された人が見るものを見る」を字のとおりに取ると、所有者は相手の捨て札の中身と、相手だけが見た山札の上を知ってしまう。Dominion-Alchemy-Rules の PDF 5 ページ目はそのターンに見るカードとカードの効果で見るものを、Dominion2nd の PDF 9 ページ目は捨て札を調べないことを言う。所有者はそのターンの Clean-up で相手の次の手札を見るので、その後の `hand_seen` は手札全部になる。`Vis::Owner` は操る人にも数える。Q-0010 にした。2026-12-16 にユーザーが選択肢 A と答えた。
- 再生（B の指摘）: G5 の別の乱数だけではサイトのログを再生できない。観測の単位で、抜けた結果は札のない出来事として位置を残す形にした（`Event::Drew { card: None }`）。相手がログに出ない札を後で使った時点で、`Script` は `Mismatch::Draw` を記録する。ログを読む道具が、後の公開の出来事から隠れた引きを埋め戻し、最後まで見えない札だけに別の乱数を使う必要がある。見る、公開する、山札から捨てる時の `Chance::card` の呼び出しも、ログの別の動詞と対応させる。
- 一人のプレイヤーが見てよいログ: この版は定義しない。履歴をモデルに渡す単位、またはサイトのログと合わせる単位が、相手の決定点での選択を持たず、私的な答えが示す札の名前を持たない形を定義し、「ログと再生」の最初の項の組で確かめる。
- 性能の見積もり（B の見積もり、測っていない）: 単純な使用1回は、試作の 1 手 38.8 ns の 1.2 から 3 倍。窓の確認をタイミングごとの印で行えば 1.2 から 1.5 倍、種類を走査すれば 2 から 3 倍。状態で最も大きいのはフレームのスタックである。最初に測るもの: Village、Smithy、財宝の王国で、決定1回あたりの ns と、決定ごとのフレームと窓の数。実際の対局途中の `State` の `let b = a;`。窓の走査と `legal()` に使う時間の割合。
- 大きさをさらに減らす案（`State` 19,880 バイトについて。値は型の大きさからの計算で、測っていない）:
  - フレームの積み 9,602 バイト（800 × 12 + 2）。段の数を減らす道は、上の「フレームの積みの大きさと、測った費用」の後にある。フレームを 10 バイトにすれば 1,600 バイト減るが、整列を1にし（`MayAct` の `CardId` をバイトの配列にする）、`Marks`、`Step`、札の組（`Cards0` など）を 9 バイト以内にしなければならない。`Marks` は1人の窓に 9 種類まで、札の `enum Frame` は 8 バイトまでになる（今は Hunter と Populate が 9）。tag を除いた大きさは、`Marks` が 11 バイト、`Step` と札の組が 10、`Window` が 9 である。
  - 保留効果の項目 20 バイトのうち 12 は `Option<Frame>` である。`later` のフレームは大きさ 0 なので（カード、変種）の3バイトで足り、24 項目で 216 バイト減る。値を番号から作り直すために、`later` の構造体の全部に `Default` が要る。1% なので、していない。
  - `Played`（8 バイト、256 件）の `by` と `kept` は `u16` で、番号 256 個と「なし」を持つ。場の記録の上限を 255 にすれば1バイトずつになり、512 バイト減る。
  - `Own`（1人分 1,912 バイト）の `selected` と `possessed_trash` は、どちらも `Counts`（63 バイト）である。1つにまとめれば、2人で 126 バイト減る。
  - 種類の上限 `MAX_KINDS`（63）を型の引数にして小さくすると、`Counts` と `KindTable`（256 バイト）が縮む。63 を超える種類は ADR 0010 の見直しの条件なので、拡張を足す計画と合わせて決める。
  - 複製と部分の複製: `let b = a;` は `State` の全部を毎回写す。`b.clone_from(&a)` は、フレームの積みだけは生きている部分を写す（「フレームの積みの大きさと、測った費用」）。ほかの表も同じにする時、山札の `len` より後と、場の記録の割り当ては、生きている前の部分という形をしていない。
- 待てるもの（続き）:
  - 保留効果をまとめる鍵に「熟した」印を足す。登録した時点を鍵が持たないので、持ち主のターンの始めの窓の中で登録した効果が、熟した効果とまとまり、1ターン早く動く。ターンの始めに札を使う M1 のカードはない。
  - 山札の見えない部分の「見た」数。今は、シャッフルや Famine の混ぜ込みで、相手が捨て札について知っていたことが区別のない `pool` になる。知識は失うが、漏れはない。
  - 方策が相手の決定の種類を見るなら、Library の飛ばす決定と、Sentry の自動の順は、札の種類を漏らす。
  - 種類で持つ `Fired::moved` は札を見失えない（後の Watchtower）。
  - Mint は Famine と同じ種別で絞った一括の移動を使える。
- M1 のカードは全部、準備が受け入れる。残る作業: 77 枚の全部のフックについて、書く手順の数と、それが積むスタックの深さを測る道具を作る（`Steps` に上限がないので、測る対象はスタックの深さになる）。
- 実行のループに残るもの:
  - エンジンは、いつも P0 から始める（「実行のループの単位で決めたこと」）。まとめて進める環境は、エージェントの席を自分で無作為に決める必要がある。
- カードを別の crate に移す: `pub(crate)` のものがカードから見えなくなり、封印が網羅になる。
- Royal Carriage の呼び出しの記録が、Vassal が申し出ずに終わったことを公開の捨て札から読み、上の2つの Vassal の形と `window_two` の形を解くのは、記録を作り直す後の単位の仕事である。
- Inheritance の選ぶ札の条件 `in_supply`: Supply の外の札で条件に合うものが今はないので、テストがない。Supply の外に 4 コイン以下の Command でも Duration でもない Action を置く単位で、テストを足す。

## 財宝をまとめて出すモード

2026-12-16 のユーザーの決定である（Q-0006）。財宝の段の答え `TreasureAnswer` に `PlayAll` を足した。手札の財宝のうち `Autoplay::Safe` のものを `Slot` の順に出し、`Autoplay::Unsafe` のものは手札に残す。財宝のカードは `AUTOPLAY` を書かないとコンパイルが通らない（`build.rs` が種別から確認を作る）。dominion.games の自動の財宝出しが何を除くかは、ユーザーの記憶（Cursed Gold、Fool's Gold、Goat、持続の財宝など）で、確かめていない。エンジンの印は、カードの効果から各カードの作業で決める。

## 後のマイルストーンの仕組み

核の型を変えるものは最後にまとめる。

- 山とプレイヤーのトークン: `Pile::tokens` と `Tokens`。+1 カードなどの山のトークンは `When::Played` で働く。核の変更なし。
- 交換する Traveller: 場から捨てる時の窓と、交換の手順。核の変更なし。
- Ally と Prophecy: 窓では `Source::Landscape` で名前を持つ。Ally は両者の `Live::Table` で Favor を払える時だけ、Prophecy は Sun が 0 になった後だけ候補にする。
- Villager と Coffers: `Tokens` の数。使うのはアクションと財宝の段のモード。核の変更なし。
- Exile: `Loc::Exile` と `Counts` をプレイヤーごとに。列挙の値を足す。
- Horse: 非 Supply の山と、山へ戻す手順。核の変更なし。
- 分割の山と Castle: `PileOrder::Column`（下の「順のある山」）。回る山も同じ列に載る。
- Shelter: 準備の初期の山札。Overgrown Estate は動く札の `Live` を足す。
- Ally と Favor: ランドスケープと `Tokens` の数。Cave Dwellers の始めの効果も `Source` で窓に並ぶ。
- Shadow: シャッフルの後に山札の下に置く。山札の位置の列で表せる。
- コストの減少: `cost_of` の1か所と `Turn` の数。核の変更なし。
- 獲得、購入、廃棄、捨て、公開の時の効果: `When` の値と、その手順の窓。動いた札は `Fired::moved`。Watchtower と Trader の置き換えも、獲得の手順の窓で書ける。
- 同時の効果の順をプレイヤーが選ぶ: `Window`。区画の札以外の源も `Source` で並ぶ。
- 動いた後の札を効果が探す: `PlayRef` の世代。数の区画で「今獲得した札」を探すには区画ごとの出口の数を足す。
- 何種類もの追加ターン: `TurnKind` の値と、種類ごとの数。

核の型を変えるもの: 手札や捨て札で同じ種類を区別するカード、63 を超える種類（ADR 0010 の見直しの条件）。Omen と Prophecy の Divine Wind は、準備で決めた種類と容量の確認を対局の途中で変える。

## サイズの測り方

型の大きさは `std::mem::size_of` で測る。`State` と `Observation` は `cd engine && cargo run --release --locked --example speed -- state 33 200 40 1` の `sizes` 行に出る。ほかの型は `cargo test --release --locked --lib print_sizes -- --nocapture` で測った（どちらのビルドでも `State` は同じ大きさである）。

脇の札の2つの表（`Zones::waiting` と `Pending::groups`）の費用は、`cargo build --release --example speed` の後の `/usr/bin/time -l target/release/examples/speed state 33 200 40 1` を、表のない main（342fb4c）とある版（0a829fb）で 5 回ずつ交互に動かした中央値で、命令数が 92.36 億から 94.13 億に 1.9% 増え、`copy_into`（`clone_from`）は 89.8 ns と 88.7 ns で変わらない（時間は共有の機械）。`b.clone_from(&a)` は2つの表の生きている項目だけを写す。命令数の残りの差は、全体の複製と `observe` の分である。

| 型 | 大きさ（バイト） |
|---|---:|
| `State` | 19,880 |
| `Observation` | 20,016 |
| `Frame`（最大のフレーム、`FRAME_MAX` は 12） | 12 |
| `Zones`（`WAITING_CAP` = 387 枚） | 7,426 |
| `Own`（1人分） | 1,912 |
| `InPlay`（場の記録 `IN_PLAY_CAP` = 256 件） | 2,260 |
| `Pending`（`PENDING_CAP` = 24 項目、`SHARES_CAP` = 300 組、`GROUPS_CAP` = 120 項目） | 2,286 |
| `Stack`（`STACK_CAP` = 800 フレーム） | 9,602 |
| `Answers`（`ANSWERS_CAP` = 8 効果） | 98 |
| `Deck`（`DECK_CAP` = 1024 位置） | 1,090 |
| `KindTable` | 256 |
| `Turn` | 82 |
| `Played`、`Listener`、`ExtraTurns`、`Step`、`Me`、`Counts` | 8、20、14、10、6、63 |

大きさの大半は、容量の表の上限で決まる（フレームの積み、場の記録、山札の位置、保留効果）。複製の時間は「フレームの積みの大きさと、測った費用」にある。

## 準備が足す山と初期札の単位

決まりは [dark_ages.md](../rules/cards/dark_ages.md)、[prosperity.md](../rules/cards/prosperity.md)、[cornucopia_guilds.md](../rules/cards/cornucopia_guilds.md) にある。札は Bandit Camp と Spoils、Shelters の3種、Platinum と Colony、Young Witch である。

- 対局の設定: `Kingdom::with_colony` と `Kingdom::with_shelters`。どちらも頼まなければ使わない。Bane は `Kingdom::with_added` が名指しし、名指しのない王国は準備が断る。無作為の王国は `with_drawn` が当てはまる山から一様に引く（Q-0600）。
- 山: Spoils は `Companion::Pile` の Supply の外の山（15 枚）。Shelters は `Companion::Shelter` で、山を持たず、各プレイヤーの Estate 3 枚と入れ替わる。Estate の山は 8 枚のままである。Bane は王国の11番目の山で、自分の準備（Heirloom、脇の山、Trait、Obelisk）を持つ。
- 足した山は `Landscapes::added` が、足した理由の札と一緒に持つ。札は `State::added_for` で読む。Ferryman や Approaching Army を足す時は `ADDS` に行を足す。
- 終わり: Colony の山が空になったターンの終わりにも対局が終わる（[turn-structure.md](../rules/turn-structure.md)）。
- 符号化: Young Witch と Shelters の対局は欄がないので断る（Q-0601）。Colony と Bandit Camp は受け入れる。
- 自己検査の記録（`selfcheck/setup_piles.rs`）は、次を数える。Spoils の山の枚数が、獲得と手札からの使用（山へ戻る）に合うこと。Bandit Camp の使用1回に Spoils の獲得が1回（Reckless なら2回）であること。Hovel が、手札にある人の勝利点の獲得ごとに尋ね、ほかでは尋ねず、廃棄すると1枚だけ廃棄置き場に行くこと。廃棄した Overgrown Estate が1枚引くこと。Young Witch の当たり1回に、Bane の公開か Curse がちょうど1つであること。準備の時の Shelters、Estate、Colony、Platinum、Spoils の枚数と Bane の山。2枚引きは、引かない手順の廃棄（Chapel など）と同じ手順でだけ見分ける。山札の上の見た札や公開した札から廃棄した時は、その枚数より山札と捨て札が多い場合だけ引くと数える（見ている札は引けない）。

## Way of the Mouse の単位

決まりは上の「M1 が動かす仕組みの通し」の Way of the Mouse の項。ここには、ログ、観測、容量、確かめを書く。

- ログと読み: 脇の札の使用は `view::Play::Aside` で、`Step::PlayAside` が書く。Way に使った札の `Play::Entered`（または `Again`、`Supply`）の直後に来るので、「使った、続いて脇で使った」が Way の使用と読める。観測の確かめ（`obscheck.rs`）の動詞は `PLAY_ASIDE`（「play aside」）。
- `forgotten` の決まり: 脇の札は対局の間ずっと公開で、Duration でなく、動かない。そのため使用の後に観測に残るのは、そのターンの使用の数（`Turn::played`）だけである。`PLAY_SUPPLY` と同じく、同じステップの中で後にターンの始めの印が来る時だけ落とす。Way で使った Duration が残るかどうかは、その札自身の `PLAY` と `visible` が読み分ける。テスト `a_play_aside_followed_by_the_next_turn_s_start_is_forgotten`（読みは違い、観測は同じ、`Apart::Forgotten`）。
- 観測: `Landscapes`（Way と脇の札の種類）は公開で、観測の状態がそのまま持つ。脇の札は持ち主のない長く脇に置く記録で、読み手は `Observation::mouse()`。行は欄 `landscapes` と `mouse` を持つ（下の「符号化の行の単位」）。
- 容量: Way の選択は `Playing` の場所に立つので、フレームを増やさない。Way を使った使用は自分の指示で使用を入れ子にせず、脇の札の使用1段（その `Resolved`）だけを入れ子にする。脇の札が札を使わない時、`stack_bound` は1足す。Vassal の時は、王国の Action の札の1枚ごとに2段（Band of Misfits と Overlord は3段）で、`pinned_bound` は Action の札1枚ごとに少なくとも1。11 山（Band of Misfits、Overlord、Throne Room、Royal Carriage、Bandit、Sentry、Harbinger、Library、Artisan、Mine、Remodel）で、Way なし 68 フレーム、41 記録。Village を脇に置くと 69、41。Vassal を脇に置くと 248 フレーム（`STACK_CAP` 512）、111 記録（`IN_PLAY_CAP` 256）。保留効果の上限は脇の札の種類も数える（Merchant なら1人1つ）。テスト `the_worst_kingdom_with_the_way_fits`。`State` の大きさは変わらない。
- 確かめ: 自己検査の新しいプール 34（`WAY_POOL`、33 枚と Way of the Mouse）。王国の約半分に Way が入り、脇の札は、プールの札のうち準備が受け入れるものから一様に選ぶ（`random_kingdom_of`、種は対局の種）。自己検査は Way の選択を1回の脇の札の使用として数え、エンジンの数と比べる。Royal Carriage の呼び出しの記録（`Resolving`）は、Way の選択とその答え（どちらも公開）をたどる。記録を持つ使用は、始まる時に Way の選択を1回ずつ尋ね、脇の札の使用は尋ねない。そこで Way の選択は、まだ始まっていない使用を持つ一番上の記録の次の使用を始め、その上の使用は終わっている。Way を選んだ使用は自分の選択を尋ねず（Throne Room、Band of Misfits、Overlord、Vassal）、Royal Carriage と Ratcatcher は場に残って、終わりが窓になる。札の指示を選ぶと、場に残っていた Royal Carriage と Ratcatcher はマットに移り、それをした使い直しは対象を場から出す。脇の札は Supply にないので、その種類の札が尋ねたら脇の札の使用で、記録を持たない。記録がたどった所で、エンジンの誤りが1つ見つかった: Way で場に残った Royal Carriage か Ratcatcher が使い直しで札の指示に従ってマットに移った後も、呼び出された窓がもう一度開き、マットのほかの Carriage を呼べた（Dominion-Adventures-Rules の PDF 14 ページ目は、場にある Action だけを使い直す）。今は、対象が場を離れた `ActionResolved` の窓は源を出さない（`Window::sources`、テスト `a_replay_that_moves_the_card_to_the_mat_closes_its_window`）。書き間違いの行 `aside_play_uncounted_in_a_replay`（Way の生成のテストが拒む）、`window_open_after_the_card_left_play`、`check_setup_accepts_a_way` を足した。シナリオの生成（`the_way_kit_s_random_turns_agree_with_the_engine`）は、脇の札が Ratcatcher、Moat、Merchant、Vassal、Village のターンを作り、Supply の札への Way、Royal Carriage の使い直しへの Way、操られたターンの Way、脇の Vassal の使用、Throne Room で2通りに使った Caravan、Way だけで使った Caravan に届き、Caravan が残る数を独立に数えて比べる。
- Python: `Game(...)` は王国の札の名前に加え、`landscapes` と `mouse` の引数を受け取り、Way、Event、Inheritance のある対局を作る。

## Inheritance の単位

決まりは上の「M1 が動かす仕組みの通し」の Inheritance の項と、`docs/rules/cards/adventures.md` の Inheritance の節。ここには、種別の読み手、ログ、観測、容量、確かめを書く。

- 種別の読み手: `State::types_of(slot)` が、カードの種別を答える1か所である。持ち主の Estate が受け継いだ札の種別と能力を得る旧い規則（AD p.17）は実装しない。今の形は、手番のプレイヤー（操られたターンは操られた人）が Inheritance を買っていれば、どこにある Estate にも Action と Command を足し、対局が終わった後は足さない。読み手は全部この関数を通る。行動のフェイズの合法手（`ActionPhase`）、財宝の答えと「まとめて出す」、購入の `NoActionBuys`、Night、Royal Carriage の窓の Action の確かめ、`DiscardAside` の種別、Attack の窓、`offers_way`、Throne Room、Vassal、Library、Bureaucrat（Victory）、Bandit、Mine、Band of Misfits と Overlord と Inheritance の Supply の札、Fear、Pooka、The Earth's Gift、Locusts、観測の引いた札の確かめ（`DrawnFields`、`observe.rs` の `Hidden`）。印刷の種別（`info(id).types`）を読む所は、どれも Estate の札についての問いではない。準備の王国の確かめ（山の問いなので、Estate の山は Action の山でない）、ランドスケープの種別（Way、Event）、Night の有無、自己検査の Duration と財宝の数え方（Estate は Duration でも財宝でもない）、テストの札の絞り込み。対局の終わりの得点は `SCORE` で、種別を読まない。能力は `State::behavior` だけで、Estate は脇の札のトリガーも Duration の判定も持たない（テスト `an_estate_does_not_react_as_its_set_aside_moat`）。
- 購入: `BuyAnswer::Event` は `Choice::Card(INHERITANCE)` で、方策の出力は 792 のまま。
- ログと読み: 購入は `Entry::Bought { player, event }`（公開）、脇に置く札は `Verb::Inherit`（公開、札の名前）、Estate の使用は `Play::Entered`、脇の札の使用は `Play::Aside` で、Way of the Mouse と同じ組である。観測の確かめの読みは、購入に `BOUGHT`（「buy an Event」）、脇に置く札に `INHERIT`、脇の札の使用に `PLAY_ASIDE` を書く（テスト `the_purchase_and_the_card_under_the_token_are_read_and_logged_for_both_players`、`every_way_of_playing_a_card_is_read_with_its_case_as_the_log_holds_it` の Estate の場合）。`forgotten` に決まりは足していない。購入と脇の札は対局の間ずっと観測に残る（下）。Estate の脇の札の使用は、Way の脇の札の使用と同じく何も動かさず、使用の数だけを残すので、`PLAY_ASIDE` の今の決まり（同じステップの後にターンの始めの印が来る時だけ落とす）がそのまま当てはまる。
- 観測: 各プレイヤーが買ったか、トークンの下の札は何かは、両者に見える（`Observation::inherited`）。脇の札は持ち主のある長く脇に置く記録で、どの区画にもない。観測の確かめは、それを札の数え合わせに入れる。行は欄 `inherited_bought` と `inherited_card` を持つ（下の「符号化の行の単位」）。
- 容量: Estate の `RUNS` の `plan` は 1（脇の札の使用）。`Kingdom::heir_levels` が、Inheritance のある王国の `stack_bound` に、脇の札になりうる札か Way の札が札を使う時は Estate 14 枚の1枚ごとに3段（Estate、脇の札の使用、Way の札の使用）、そうでなければ2段を足す。`pinned_bound` は前の場合に 14 を足す。`card_players` は王国の山だけを数え、Estate は `heir_levels` が数える。11 山（Band of Misfits、Overlord、Throne Room、Royal Carriage、Bandit、Sentry、Harbinger、Library、Artisan、Mine、Remodel）で、Event なし 68 フレーム、41 記録、Event あり 110、55、Way に Village を置くと 111、55、Vassal を置くと 290、125 で、どれも準備が受け入れる。プール 35 の王国 20,000 に Event を足しても、拒む王国はない（テスト `inheritance_bounds_and_the_kingdoms_setup_refuses`）。自己検査は、Event が上限を超えさせる王国があれば、Event を引かない。`State` の大きさは前と同じ（`cargo test --release --locked --lib print_sizes -- --nocapture` は main でもこの枝でも `State 11318`）。
- 確かめ: 自己検査の新しいプール 35（`EVENT_POOL`、プール 34 と Inheritance）。王国の約半分に Event が入り、Way の引きの後に、別に引く（`with_ways`）。自己検査の独立の記録は、Estate の使用ごとに、使ったプレイヤーのトークンの下の札（公開）を1回数える。Way のある対局では、Estate の Way の選択の答えがどちらを使うかを決める。呼び出しの記録（`Resolving`）は、トークンの下の札の種類が尋ねた時、それが一番上の、終わっていないかもしれない Estate の使用の中だと置き、Throne Room と Vassal の自分の尋ね方と同じく、使用ごとに1回までとして数を絞る。尋ね終えた Estate の使用（尋ねた回数が使用の回数に達した記録）は、尋ねた札ではない。Throne Room は Way に渡さない使用ごとに必ず1回選ぶので、Estate の上に選び残しのある Throne Room の記録があれば、尋ねたのはその記録である。分からないとするのは、脇の札が Vassal で、申し出の残る Vassal の記録が Estate の上にあるか、Estate の下（解決中と分かる最初の記録まで）にある時である。Vassal は捨てた札が Action でなければ申し出ずに終わる。その札は捨て札に公開されるが、記録は捨て札を読まない（決定と答えと、マットと場だけを読む）ので、Vassal が申し出ずに終わったことが分からない（2つの Vassal の記録の時と同じ）。Vassal の記録には、Estate の上にある形と、Estate の下にある形がある。どちらの形も、テスト `vassal_shapes_the_record_cannot_tell_count_the_known_plays` が、決めた答えから分かる使用の数（上の形: Throne Room 1、Estate 2、Vassal 3、Village 1。下の形: Throne Room 1、Estate 1、Vassal 3、Village 1）をエンジンの数と比べる。記録は失われるので、記録との比べ合いには頼らない。下の形の記録の並びでの `heir_ask` は `heir_ask_is_unsure_with_a_vassal_record_below_the_estate` が確かめ、変異の行 `heir_ask_ignores_a_vassal_below_the_estate` を足した。もう一つの限界は、2つの窓のどちらの話か分からない `window_two` の失いで、手札の Estate の脇の Throne Room が Vassal を選ぶ形である。これは Estate の使用ではない前からの形（Throne Room が Vassal を使う）と同じ限界である。測った回数（PR 45 の2回目のレビュー、プール 35）: 上の形は 140,000 局で 15 回、どの手番にも後の Carriage の呼び出しがなかった。下の形は、種 20262081 と 20261222 でそれぞれ 40,000 局に1回（種 1 と 7 では 0 回）。Estate の形の `window_two` の失いは 140,000 局で1回で、その後に分からない呼び出しが少なくとも1つあった。6f907da の上のコーディネーターの実行 `selfcheck 100000 2000 20261219 1000 35` では、分からない呼び出しは 13,749 のうち 1 と 89,546 のうち 9、プール 34 では 0 と 0 だった。直しの2回目の前後で、`selfcheck 20000 2000 SEED 1000 35` の分からない呼び出しは変わらなかった: 種 1 は前後とも 0（2,603 のうち）と 0（17,489 のうち）、種 20262081 は前後とも 0（2,849 のうち）と 2（18,157 のうち）。失敗は 0。PR 45 のレビューの直しの回までは、Estate の上に同じ種類の記録があればいつも分からないとしていて、脇の Throne Room が手札の Throne Room を選んだ後、その Throne Room の選択で記録を失い、Royal Carriage の呼び出しが分からなくなっていた（プール 35、20,000 対局、種 1、7、20261219 の Greedy で 1、3、2）。購入は、対局の終わりに、各プレイヤーが選んだ回数とトークンを比べる。終わりの札の数は、区画ごとに数え、トークンの下の札を持ち主の札として足し、`Zones::owned` と比べる。`selfcheck 20000 2000 1 1000 35` は失敗 0。Event の入った対局は 9,830、購入は Uniform 429、Greedy 13,156（選べる札がなかったのは 0 と 4）、Estate の使用は 2,221 と 133,101。分からない呼び出しは、直しの回の後、種 1 で 0（2,603 のうち）と 0（17,489 のうち）、種 7 で 0（2,801）と 0（17,754）、種 20261219 で 0（2,507）と 0（17,502）。プール 34 の種 1 は main と同じ 0 と 1 で、Inheritance の入らない対局の形である。`obscheck 3000 5 12000 20261996 1000 35` は失敗 0。書き間違いの植え込み（コミットしない写し）: 「Royal Carriage の使い直しの中で、Estate の脇の札の使用を数えない」は、プール 35 の `selfcheck 20000 0 1 1000 35` で Uniform 10、Greedy 612 の不変条件の失敗で落ちた。シナリオの生成（`the_inheritance_kit_s_random_turns_agree_with_the_engine`）は、選べる札のない購入、手札、Throne Room、Royal Carriage、Vassal からの Estate の使用、買った人の操られたターンの Estate と、操る人の自分のターンの Estate、脇の札が Moat、Vassal、Throne Room、Village、Militia、Band of Misfits と Overlord が Estate を選べないこと、Way のある対局に届き、どの手順でも使用の数を比べ、分からない呼び出しを許さない。直しの回で、脇の Throne Room が手札の Throne Room か Band of Misfits（Supply の Throne Room を使う）を選ぶ手番と、Throne Room が Estate を使い、その使用の中で Throne Room を選ぶ手番の 10 個を足した（`a_throne_room_s_pick_above_an_estate_keeps_the_record`）。植え込み「脇の Throne Room が選んだ Throne Room の使用をエンジンが1回少なく数える」は、このテストで落ち、プール 35 の `selfcheck 20000 2000 1 1000 35` で Uniform 82、Greedy 313 の失敗で落ちた（この植え込みは Way の脇の Throne Room にも効く）。
- 形式モデルとターンの確かめ: `PlayInPlace.tla` の `PEst` は、Estate の使用が脇の札を `Aside("inh")` で置いたまま使う形で、`TypesNow` は手番のプレイヤーの購入で Estate に Action と Command を足す。どちらも今のコードと同じなので、読んで変えず、道具も動かさなかった。`verify-turn-sequence` の確かめは追加ターンの列を見るもので、Inheritance は触らない。読んで変えなかった。

## Trait の単位

規則と導いた読みは [cards/plunder.md](../rules/cards/plunder.md) にある。ここには、山の数が増えることを読む所、ログ、観測、符号化、容量、確かめを書く。

- 準備: `Kingdom::with_trait(Trait, 山)` が Trait をランドスケープに足し、山と組にする。王国の山でない、Action でも Treasure でもない、もう Trait がある、Trait でないものは `SetupError::Trait` で拒む。山を名指していない Trait は `start` が拒む。
- 山に戻る動き: `cleanup_discard` が、`Move::Cleanup` の前に、Reckless の山ごとに `Move::ReturnFromPlay` を1つ行う。手番のプレイヤーの場の、残らないその種類の札が、数に落ちたものも記録のあるものも一度に山へ行く。先に動かすので、`Chance` が選ぶ捨て札の一番上の候補に入らず、捨て札にもシャッフルにも入らない。戻る札しか捨てるものがない Clean-up は、捨て札の一番上を変えない。
- 場から捨てる効果: 受け入れるカードには Clean-up のほかにない。`Step::Discard` は、`from` が場で、札が Reckless の山のものなら assert で止まる。

### 山の数が増えることを読む所

Supply の山の枚数は、獲得と Inheritance で減り、`ReturnFromPlay` で増える。山の枚数を読む所と、増えてよい理由。

| 読む所 | 増える時 |
|---|---|
| 終わりの条件（`end_turn`、`State::empty_supply_piles`） | Clean-up の後に今の枚数を読む。空の山の数を覚える欄はない |
| 札の総数の検査（`Zones::census`） | 山の枚数も足した総数を準備の数と比べるので、増減の向きによらない |
| 決定化（`Observation::determinize`）と `obscheck` の札の数え合わせ（`accounts_for_every_card`） | 山の枚数は公開で、観測がそのまま持つ。隠れた札は持ち主の札から決まり、山からは導かない |
| `obscheck` の `Step::Gain` の読み | 1つの獲得の手順の前後の差を読む。戻る動きは Clean-up の手順の中にあり、重ならない |
| `obscheck` の Clean-up の読み | 増えた分を `RETURN` として読む（下） |
| ログ（`view.rs`） | 獲得も戻る動きも、動いた枚数から項目を作る |
| 容量（`IN_PLAY_CAP` ほか） | 1種類の札は山の枚数より多くはならない。戻った札は記録を手放すので、`pinned_bound` は変わらない |
| Supply の札を選ぶ決定（購入、獲得、Band of Misfits、Overlord、Inheritance） | 決定のたびに今の枚数を読む |

### ログと観測

- ログ: 戻る札は `Verb::ReturnFromPlay` で、両者に札の名前と枚数を見せる。1手の並び（`rank`）では最後に来る。2回目にたどることは、ログの項目を持たない。観測がフレームの積みとして持つ。
- 観測: どの山に Trait があるかは `Observation::traits()` で、両者に準備から見える。戻る札は、場（公開）から山（公開）へ動くので、持ち主の山札と捨て札の枚数にも、相手が知らない札の数（`Observation::unknown`）にも残らない。
- 観測の確かめの読み: `obscheck.rs` の `step_seen` に2つ足した。戻る札の `RETURN` と、2回目にたどり始め、手が止まった時にその途中であることの `FOLLOW_AGAIN` である。後の方は、Throne Room の2回目の使用の `PLAY_AGAIN` に当たる公開の事実で、観測はフレームの積みに持つ。読みがないと、相手の Reckless の Chapel で、1回目の途中の世界と2回目に入った世界の観測の違いを、読みにない違いとして落とす（`obscheck 3000 5 12000 20262210 1000 36` の `throne_worlds` 4538 組目ほか）。`forgotten` に決まりは足していない。テスト `a_reckless_card_s_second_time_and_its_return_are_read`。
- 符号化: 行の `pile_trait` の欄が、種類の欄ごとに、その山に付いた Trait のカード番号を持つ。`encode::check_setup` は Trait のある対局を拒まない。

### 容量

- `stack_bound`: 1回目にたどる間、2回目の `Playing` が1つ下で待つ。待つのは、入れ子の使用の段のうち、Reckless の札の使用で、その札が札を使うものだけである。`Kingdom::again_levels` が、その札の枚数、その札を Supply に置いたまま使える札（Band of Misfits、Overlord）の枚数、その札をトークンの下に置ける王国では Estate 14 枚を足す。一番内側の使用の分は `stack_bound_of` の `again` が足す。Way を使った使用は `Playing` を残さない。脇の札は王国の山の札でないので Trait を持たない。
- 上限に届く形: Throne Room か Vassal が Reckless の時、10 枚ずつの鎖の底で Attack に Moat が答えると、測った深さが上限と等しい（37 フレーム。Trait なしは 27。テスト `the_deepest_chain_reaches_the_stack_bound`）。Royal Carriage が Reckless の時の上限は、要るより大きい（札を使うのは呼び出しで、使った時の指示ではない）。
- `pending_bound` と `pinned_bound` は変わらない。2回目が登録する保留効果は1回目のものと同じ値で、重なって数になる。使用が固定する記録は、たどる回数によらず1つである。
- `RUNS`: Cheap と Reckless の行は全部 0。フックがない。
- Cheap は、5 コインの Action をトークンの下に置けるようにする時だけ、上限を変える（`Kingdom::may_inherit`）。
- 拒む王国: プール 35 の王国 20,000 に Cheap、Reckless、両方を足しても、準備が拒む王国はない。`stack_bound` の最大は 313 である（テスト `trait_bounds_and_the_kingdoms_setup_refuses`）。`State` の大きさは変わらない。

### 確かめ

- 自己検査のプール 36（`TRAIT_POOL`）: プール 35 と2つの Trait。王国の約半分に Cheap、Reckless、両方のどれかが同じ確からしさで入り、山は Trait を受ける山から一様に選ぶ。引くのは Way と Event の後なので、35 までのプールの対局は変わらない。上限を超えさせる Trait は、Event と同じく足さない。
- 独立の記録（`TraitRecord`）: 選択だけから、使用の数、Way を使った使用の数、場に出た Reckless の札の数を数える。対局の終わりに、エンジンが指示をたどった回数とそのうちの2回目の回数、山に戻した枚数と比べる。戻した枚数は、場に出た枚数から、終わりにマットと場にある枚数を引いたものに等しい。Royal Carriage の使い直しの的を `Resolving` が言えない時は、公開のログで呼び出しの後に最初に「もう一度使った」札を読み、その使用を数える（`replayed`）。幅は許さない。
- 使い直しの記録（`Resolving`）: Throne Room、Band of Misfits、Overlord、Vassal が Reckless なら、1回の使用で2回尋ねる。記録は尋ねた回数を、使用の回数にたどる回数を掛けたものと比べる。
- 形式モデルとターンの確かめ: `PlayInPlace.tla` は Trait を持たない。Reckless は使用を増やさず、場に残る札の決まりを変えず、残らない札の行き先だけを変えるので、モデルが言うこと（使用の入れ子、残る札、置いたまま使う使用）は今のコードと同じで、変えていない。Reckless の使用そのものはモデルで確かめていない。`verify-turn-sequence` の対局は、王国の山だけのプール（33 種まで）から選ぶので Trait が入らない。Outpost、Possession、Caravan を2回たどる時のターンの列は、札のテストと、プール 36 の自己検査が動かす。

## Tomb と Pooka の単位

規則は [cards/empires.md](../rules/cards/empires.md) の Tomb の項と、[cards/nocturne.md](../rules/cards/nocturne.md) の Pooka と Cursed Gold の項にある。

### 動かし方

- ランドスケープの発火: `Window::table_trigger` が、窓の時点を聞くランドスケープのトリガー（`Live::Table`）を1つ返す。窓が源を並べる時と `fire` が動かす時の両方がこれを読む。どのランドスケープも同じ道を通り、Tomb だけの分岐はない。源が1つで必須なので、`auto_single` では尋ねずに解決する。切った対局では、Tomb だけが答えの決定になる。
- 何枚かの廃棄: 全部を動かした後、廃棄した札ごとに窓を1つ積む。トークンは窓のプレイヤー（廃棄した人）が得る。
- 札が連れてくるもの: 準備は、王国の札と Way of the Mouse の脇の札の `COMPANIONS` を読む（`Kingdom::companions`）。Heirloom は種類の最後の `Slot` に入り、山を持たず、各プレイヤーの初期デッキの Copper 1枚と入れ替わる。Copper の山は、60 枚から配った分を引いた枚数である。Supply の外の山は「Druid と Boon の単位」にある。
- 観測: トークンは `Observation::vp_tokens` で両者に見える。Heirloom の種類と枚数は公開の種類の表と札の総数から分かり、どこにあるかは普通の札と同じに隠れる。
- 符号化: 版 8 には勝利点トークンの列がない。`encode::check_setup` は Tomb のある対局を `SetupError::NotEncoded` で拒む。Pooka のある対局は通る（テスト `a_game_with_tomb_is_refused_by_the_encoding_and_one_with_pooka_is_not`）。`random_kingdoms` の候補は、準備が受け入れる王国の札（`accepted_kingdom_cards`）のうち `check_setup` も通すもので、Pooka を含む。同じシードで引く王国は、この候補が増えるたびに変わる。

### 容量

- `RUNS`: Pooka（`plan` 1、`cont` 2）、Cursed Gold（`plan` 2）、Tomb（`fires` 1）の3行と、一度に廃棄する札の数の列 `trashes`（Chapel は 4、廃棄するほかの札は 1）を足した。
- `stack_bound`: 廃棄に働くランドスケープのある王国では、`Kingdom::trash_bound` が `trashes` から 1 を引いて `fires` を足した数を、廃棄する札の続きの項に足す。窓が札の数だけ同時に積まれ、一番上の窓の上にトークンの手順が立つからである。1 を引くのは、続きの項が1つ目の窓を数えているからである。同時に立つ窓は `Kingdom::trash_windows` を超えない（「Dark Ages の単位」）。Chapel と Tomb の王国で 7 で、4枚の廃棄が 7 に届く（テスト `chapel_gives_a_token_for_each_of_four_cards`）。
- `pending_bound` と `pinned_bound` は変わらない。`State` の大きさも変わらない。
- 拒む王国: プール 36 の王国 20,000 に Tomb、Pooka、両方を足しても、準備が拒む王国はない。`stack_bound` の最大は 294 である（テスト `tomb_and_pooka_bounds_and_the_kingdoms_setup_refuses`）。

### 確かめ

- 自己検査のプール 37（`TOMB_POOL`）: プール 36 と Tomb と Pooka。約半分の王国で山の1つを Pooka に替え、約半分に Tomb を足す。どちらもほかの引きと別に引くので、36 までのプールの対局は変わらない。
- 独立の記録（`TrashRecord`）: 廃棄した札を、札を名指す答えと Sentry の答えだけから、プレイヤーごとに数える。どのプールでも、対局の終わりに廃棄置き場の枚数（操られた人に戻った分を除く）と比べ、各プレイヤーのトークンと比べる。Tomb のない対局のトークンは 0 である。
- 準備の記録（`check_start`）: 各プレイヤーの初期デッキ、Copper の 60 枚、Heirloom が Supply にないことを、カードの宣言と別に書いた表（`HEIRLOOMS`）で確かめる。
- 観測の確かめ（`obscheck`）は、読みも `forgotten` も変えずに、プール 37 を通る。
- 決めた答えをする Greedy は Cursed Gold を出さない（まとめて出す選択肢が除く）。Cursed Gold の使用を動かすのは Uniform である。
- 自己検査のプール 40（`SEASIDE_POOL`）: プール 37 と、Bazaar、Fishing Village、Merchant Ship、Wharf、Cutpurse、Salvager、Warehouse、Lookout、Sea Chart、Tactician、Sea Witch、Tide Pools、Astrolabe。10 山を 46 種から引くので、13 種はそれぞれ約5局に1局の王国に入る。37 までのプールの対局は変わらない。
- 自己検査のプール 42（`MAT_POOL`）: プール 40 と Island、Native Village、Haven、Treasure Map。それより小さい番号のプールの対局は変わらない。
- 独立の記録（`MatRecord`、`selfcheck/mats.rs`）: 選択と公開のログから、各マットと Haven の群にあるはずの札を数え、1手ごとに区画と比べる。Treasure Map は、この札と手札の札の2枚の廃棄と Gold の獲得の数を比べる。
- 自己検査のプール 45（`EMPIRES_POOL`）: プール 40 と、City Quarter、Royal Blacksmith、Sacrifice、Chariot Race、Event の Delve、Windfall、Dominate、Ritual、Wedding、Salt the Earth、Legionary、Event の Advance、Banquet。Event はほかの引きの後に、王国に残るランドスケープの数（全部で 6 まで）を上限に、0 を含めて一様に選んだ数だけ引くので、40 までのプールの対局は変わらない。このプールから生成した王国は準備が断らない。Event の行は `plan` と `cont` が 0 で、廃棄する Event は `trashes` が 1 である。積みが `STACK_CAP` を超える組になるランドスケープは、生成（`with_ways`）が足さない。プール 45 の王国 20,000 の `stack_bound` の最大は 280 で、準備が断る王国はない（テスト `no_drawn_kingdom_of_pool_45_passes_a_capacity`）。
- 自己検査のプール 49（`PLUNDER_POOL`）: プール 40 と、Silver Mine、Tools、Pilgrim、Maroon、Swamp Shacks、Pendant、Crucible、Figurine、First Mate、King's Cache、Rope、Longship、Enlarge。40 までのプールの対局は変わらない。
- 自己検査のプール 51（`HINTERLANDS_POOL`）: プール 40 と 41 の札と、追加の仕組みが要らなかった Hinterlands の Crossroads、Margrave、Oasis、Stables、Spice Merchant、Wheelwright、Witch's Hut、Jack of All Trades、Develop、Cartographer、Highway の 11 種。Highway は使うたびに `Turn::cheaper` を 1 増やし、`State::cost_of` が引く。版 8 の行にその列がないので、`encode::check_setup` は Highway のある対局を拒む。自己検査は、ログの使用から数えた Highway の数と、各札のコスト（印刷のコストから Highway の数と Cheap を引いた値）を購入の決定で比べる。Develop と Wheelwright が出す獲得の候補の Potion は、廃棄か捨てた札の Potion と突き合わせる。そのターンの最初の Crossroads の +3 Actions を、手札と Throne Room の使用の直後に比べる（Way のある対局は除く）。
- 独立の記録（`CountRecord`）: Plunder の札が1手で得るコイン、Buy、Action と引く枚数を、前後の状態と公開のログから、カードのコードと別に数える（Pendant、Crucible、Figurine、Maroon、Swamp Shacks、First Mate）。Silver Mine、Tools、Enlarge が獲得できる札も同じく確かめる。手の中で効果が終わらない時（窓や後の手順が残る時）、1手が Clean-up まで進んだ時、同じ決定がもう一度尋ねられる時は、数を比べない。積みの下の札にすることが残る時（Reckless の2回目、Throne Room の次の使用、First Mate の引き）も、同じ手でそれが走るので比べない。
- 独立の記録（`EmpiresRecord`）: 上の Empires の札か Event がある対局で、選択と公開のログから数える。与える勝利点トークンは、対局の終わりに `TrashRecord` が Tomb の分と合わせて比べる。Event の購入で得る札、手札から使った5枚と Sacrifice の廃棄と Event の購入で変わる Action、Buy、コイン、引いた枚数、Royal Blacksmith が捨てた Copper は、1手ごとに比べる。Advance と Banquet で選んで得る札は、種別とコストの上限を比べる。Legionary は、Gold を公開したことと、相手が手札を2枚にするまで捨ててから1枚引いたことを、ログの順と枚数で比べる（捨てと引きは、Moat を公開した相手を除く）。自分で働く札（Rats、Squire、Hunting Grounds、Catacombs の廃棄、Lost City と Port の獲得）がログにある手は、得た札と、ターンの数と引いた枚数を比べない。窓の決定で止まった手と、Way のある対局の使用は比べない。
- Debt の記録（`DebtRecord`）: 全部の対局で、購入と返済の手だけから各プレイヤーの Debt を数え、1手ごとに比べる。購入は、そのターンを操る人に印刷の Debt を足す。返済は手番の人から 1 を引く。手番の人が Debt を持つ間の購入は失敗にする。
- 独立の記録（`OwedRecord`）: Duration が持ち主の次のターンの始めにする効果を、公開のログの使用から、起きた順に数える。指示をたどるたびに1つで、Reckless の山は2つ。すぐ後に Way の脇の札を使った使用は Way で使ったので数えない。Tactician は、使用のすぐ次の行いが手札を捨てることの時だけ数える。場にない Throne Room（選択から分かる）がした2回目は数えず（Q-0020）、Royal Carriage の使い直しは数える。Rope と Enlarge が次のターンの始めに廃棄する枚数は、その札を名指す答えから数える。場の Throne Room か King's Cache が使った Duration に効果が残る間は、使った側の札も場にあることをターンの始めに確かめる（Tactician は除く）。
- 比べる時: エンジンは、ターンが始まるたびに、待っている効果の表と場の札を写す（`Steps::take_started`）。1手の中で過ぎたターンも、同じプレイヤーが続けてするターンも、全部を記録と比べ、効果を残す札が場にあることを確かめる。ターンの始めの窓が閉じた時に、Action、Buy、コイン（窓の中で払った Debt を足す）、手札の枚数を、記録にある効果が与える値と比べる（`Steps::take_opened`、効果の値は `OWING`）。
- 記録が言えないこと: 手札の枚数は、どの順で効果を動かしても札が足りる時だけ比べる（捨てる枚数と呼んだ Ratcatcher の数だけ始めの手札があり、引く枚数だけ山札と捨て札がある）。どの札を引いて捨てたかは比べない。`Resolving` が言えない呼び出しの札はエンジンのログから読むので、その呼び出しでエンジンが別の札を使い直しても分からない。
- 札を動かす行いのログは持ち主の区画の写しを作るので遅い。読む記録のある対局（自己検査の `Game::step` の `moves`）だけで作り、ほかの対局は使用だけのログ（`Journal::of_plays`）を作る。
- 自己検査のプール 54（`CORNUCOPIA_POOL`）: プール 42 と、Fairgrounds、Shop、Menagerie、Hamlet、Hunting Party、Horn of Plenty、Carnival、Remake、Advisor、Jester、Soothsayer。42 までのプールの対局は変わらない。
- 自己検査のプール 50（`NOCTURNE_POOL`）: プール 52 と、Bard、Tragic Hero、Conclave、Cobbler、Raider、Skulk、Cursed Village、Idol、Shepherd、Pixie、Fool の王国札 11 種（Heirloom の Pasture、Goat、Lucky Coin と State の Lost in the Woods はこれらが持ち込む）。52 までのプールの対局は変わらない。
- 数える札のわきで起きたことの記録（`Beside`、`selfcheck/beside.rs`）: 受けた Boon と Hex が動かした札と増やした Action、Buy、コイン、獲得した Skulk の Gold、Boon と Hex が獲得した Port の 2 枚目、Conclave の Action を、公開のログから 1 手に 1 回だけ読む。どの動きがどの効果のものかは、ログの1手ごとの原因で決める（「窓の中の出来事を数えない記録」）。手札、コイン、Action、廃棄、獲得を数える他の記録は、その分を足した数か、その分を除いたログで比べる。札ごとに比べるのをやめる例外は置かない。ターンの始めの記録（`OwedRecord::opened`）は、Cursed Village の獲得と Lost in the Woods の捨て札の数だけ Boon と Hex を受けたことも求める。必ず起きる動きが起きないまま他の札に移れば、そこで失敗にする。
- 名前を比べる札の記録（`NameRecord`、`selfcheck/names.rs`）: Horn of Plenty、Shop、Remake の獲得の決定に並ぶ札を、区画の枚数と今のコスト（`State::cost_of`）から数え直して比べる。そのため、今のコストそのものの誤りは、この記録には見えない。Menagerie が引いた枚数、Carnival と Hunting Party が手札に取った札と残した札、Soothsayer の Curse の獲得と引きの数は、公開のログから読む。Way のある王国ではログを読まない（Way の選択が使用と指示の間に入る）。First Mate が6枚まで引いた一手では、Menagerie が引きすぎたかを比べない（First Mate 自身の引きと公開のログで見分けられない）。引き足りないかは比べる。Fairgrounds の点は終わりに数え直し、Horn of Plenty が自分を廃棄する選択は `TrashRecord` が数える。記録がないもの: Advisor、Hamlet、Jester の全部、Shop のコイン、Remake の2回目があること、Soothsayer の Gold、Carnival が見せる枚数、Hunting Party がめくるのをやめる所。これらはカードのテストだけが確かめる。
- 自己検査のプール 58（`LISTENER_POOL`）: プール 52（Intrigue）と、動いた札自身のトリガーの 9 枚（プール 44 の足した分）と、Haggler、Collection、Hoard。
- 自己検査のプール 61（`MENAGERIE_EVENTS_POOL`）: プール 52（Intrigue）と、Menagerie の Event の Ride、Stampede、Bargain、Alliance、Toil、Demand、Gamble、Desperation、March、Enhance、Populate。自己検査は、各購入が獲得する札、残る購入とコイン、Populate が取る山、Enhance のコストの上限、Desperation が1ターンに1回であることを、Event のフレームを読まずに数える（`selfcheck/events.rs`）。
- 自己検査のプール 63（`VILLAGE_POOL`）: プール 58 と、Bridge、Mining Village、Nomads、Border Village、Farmland、Inn、Souk。Bridge は Highway と同じ `Turn::cheaper` を増やすので、版 5 の行にその列がない間、`encode::check_setup` は拒む。Inn の獲得の能力は、選んだ Action を1枚ずつ山札の上に置き、最後に `ShuffleAsideIntoDeck`（開いた脇の札はない）で山札を混ぜる。獲得の能力の中の獲得は窓の中に窓を開くので、`Runs::chains` の行（Border Village、Farmland、Souk）の `on_gain` はフレームの上限に足し合わせる。自己検査は `selfcheck/villages.rs` で、Farmland を除く6種の使用の後のカウンタと引いた枚数、Mining Village と Nomads のコイン、Border Village と Farmland と Inn が選んだ札、Inn が捨てた枚数と混ぜた後の山札、Souk が廃棄した枚数を、カードの指示を読まずに比べる。Nomads と Mining Village のコインは、廃棄や獲得の窓がほかの効果を先に尋ねる間は遅れて入るので、`villages::gave` が窓に残る分を引いて1手ごとに数える。コインを比べるほかの記録も同じ関数を足す。ターンが終わった手のカウンタは、次のターンの値になっているので比べない。
- Event のための足し分: 1ターンに1回の Event は `Behavior::ONCE_PER_TURN` で、使った印（`Tokens::events_used`）をターンの終わりに消す。Event も `COMPANIONS`（Horse の山）を持てる。購入がフレームを積む Event は、`stack_bound` に数える。
- 獲得のたびに働く効果の記録（`ListenerRecord`、`selfcheck/listeners.rs`）: 効果の数を公開のログの使用（Reckless の山は2つ、Way を選んだ使用は0）から数え、ターンのプレイヤーの獲得ごとに、その前に作られた効果の数だけ働くべき数を足し、窓で選ばれた数と比べる。窓が全部閉じた時に一致しなければ失敗する。Haggler が取った札の値段と種別、Collection の勝利点トークンも数える。購入のあった区切りでは、ターンのプレイヤーの獲得が、買った札、Haggler が選んだ札、Hoard の効果1つにつき Gold 1枚、窓でターンのプレイヤーが使った Market Square 1枚につき Gold 1枚、Port ごとのもう1枚の Port と、廃棄された札の能力が得た札（`Beside`）と、山にある限り過不足なく一致し、どれも捨て札に置かれたことを公開のログから確かめる。購入の獲得は、これらの札がなくても Farmland のある対局で確かめる。購入で別の獲得を起こす札や、獲得の行き先を変える札は、この版にはない。そういう札の単位は、記録に足す。働く順の正しさは見ない。カードのテストだけが確かめる。
- 自己検査のプール 0（`EVERY_CARD`）: 準備が受け入れる札の全部を持つ。番号のあるプールが一緒に持たない札の組が同じ対局に入るのは、このプールだけである。札を足すたびに王国が変わるので、版の間で比べる対局を持たない。CI は `selfcheck_runs_clean_with_every_card` と `ci/checks/32-engine-games.sh` で動かす。このテストは準備が受け入れる Action の全部が一度は使われることを確かめる。プールが大きいのでランダムな王国の対局では使われない札があり、その札は、それを必ず入れた王国（`random_kingdom_with`）の対局（エージェントごとに 50 局、確かめは同じ）で使われることを確かめる。
- 自己検査のプール 41（`ALCHEMY_POOL`）: プール 38 と、Familiar、University、Apprentice、Transmute、Philosopher's Stone、Vineyard。38 までと 40 のプールの対局は変わらない。
- 自己検査のプール 52（`INTRIGUE_POOL`）: プール 40 と 41 の札と、Harem、Duke、Mill、Courtyard、Shanty Town、Baron、Trading Post、Upgrade、Ironworks、Replace、Swindler、Wishing Well、Steward、Nobles、Minion、Torturer、Pawn、Courtier。40 と 41 までのプールの対局は変わらない。
- 自己検査のプール 55（`ALLIES_POOL`）: プール 52 の札と、Town、Innkeeper、Marquis、Hunter、Sentinel、Modify、Carpenter、Courier、Barbarian。52 までのプールの対局は変わらない。Allies の記録（`selfcheck/allies.rs`）は、獲得の選択肢と Courier の選択肢、Town と Innkeeper と Marquis の後の数、Hunter が取る札と捨てる札、Barbarian の廃棄と Curse を、ルールから数え直す。
- Intrigue の記録: Duke の点は持ち札の Duchy の枚数から数え直す。Harem、Mill、Nobles の点も数え直しに入る。Swindler の廃棄は選択ではないので、`TrashRecord` は Attack が届いた回ごとに、相手の山札か捨て札に札があれば1枚の廃棄が起きるはずと数える。届いた回はエンジンの Attack の繰り返し（`EachOther`）が測定の時だけ書き出すもの（`Steps::take_hits`）を読み、札の行いは読まない。捨てるだけの誤りと2枚廃棄する誤りは、終わりの廃棄置き場の枚数との食い違いになる。Potion を含むコストは、Ironworks を `COINS_ALONE`、Replace と Upgrade を `TRASH_TO_GAIN` に入れて見る。
- Wishing Well の名前の選択肢は、その対局にある全部の札（`Among::kinds`）である。名指した名前は両方のプレイヤーのログに残る（`view::said_aloud`）。観測の行には入らない。
- Alchemy の記録: Vineyard の点は、終わりに区画ごとに数えた札の印刷された種別から数え直す。Philosopher's Stone の増やしたコインは、両方のプレイヤーが知る山札と捨て札の枚数と比べる。コインだけで「以下」を言う選択（Workshop、Artisan、University、Overlord、Band of Misfits、Inheritance の脇に置く札、The Earth's Gift の獲得）と、Potion を含まないコストの札を廃棄した後の Remodel と Mine の獲得には、Potion を含むコストの札が並ばないことを、印刷されたコストで確かめる。ターンの持つ Potion は、ターンの始めは 0 で、同じターンの中では Potion の使用（エンジンの使用の数）で 1 増え、Potion を含むコストの札の購入で 1 減ることを、1手ごとに比べる。
- `State::owned_printed` は持ち札を印刷された種別で数える。`types_of` はゲームの終わりの前、手番の人の Inheritance で Estate を Action にするので、Vineyard には使わない。
- 自己検査のプール 56（`RENAISSANCE_RISING_POOL`）: プール 52 の札と、Hideout、Scholar、Seer、Old Witch、Aristocrat、Artist、Rice、Rice Broker の 8 種と、Event の Amass、Gather、Sea Trade。Event は王国を選んだ後に、何枚足すかを 0 からランドスケープの欄（6）の空きに入る数まで同じ確率で決め、次にどれを足すかを同じ確率で選び、容量に収まるものを置く。52 までのプールの対局は変わらない。
- 独立の記録（`Tallies`、`selfcheck/tallies.rs`）: Aristocrat、Artist、Rice は場の札の名前、枚数、種別から、Rice Broker は廃棄した札の種別から、Sea Trade は場の Action の数から、手札、Action、Buy、コインを数え、すぐ次の決定で比べる。そこで比べないのは、Way のある対局、途中で別の問いを挟む使用、ほかの札が使った Throne Room と Rice Broker、Reckless の Throne Room と Rice Broker、自分の誘発を持つ札を廃棄する Rice Broker である。Hideout、Scholar、Old Witch は、1手ごとのログと手の前の状態から追う（`Followed`）。引く枚数、Hideout の廃棄1枚と Victory の時だけの Curse と2 Action、Scholar が手札の全部を捨てること、Old Witch の相手への Curse と問いと廃棄は Curse 1枚までであることを比べる。ターンが終わる手も比べるが、Way のある対局と Reckless の山は比べない。Amass と Gather は、選んだ札が獲得してよいコストと種別で、その札が獲得されたことを確かめる。

## Druid と Boon の単位

規則は [cards/nocturne.md](../rules/cards/nocturne.md) の Boon の決まり、Druid、Will-o'-Wisp の項にある。

### 動かし方

- Boon の置き場所: `FateDecks` が、山、捨て札、Druid の3つを持ち、`Tokens::kept_boons` が、Clean-up まで各プレイヤーの前に置く Boon を持つ。山と捨て札は 12 ビットの集合で、順番を持たない。次の Boon は、めくる時に `Chance` が山から一様に選ぶ（`Boon::take`）。どちらのプレイヤーの観測も、どの Boon がどこにあるかを持ち、山の順番はどこにもない。
- 準備: 王国の札か Way of the Mouse の脇の札に Fate の種別があれば、12 枚を山にする。Druid があれば、初手を配る前に3つを山から取り、番号の順に並べて `FateDecks::druid` に置く（`Observation::druid_boons`）。
- 受ける手順: `Step::ReceiveBoon { player, druid }` の `druid` は、Druid の3つのうちの1つか、なし（山の次の Boon）である。Druid の Boon は、残る種類（`KEEP_UNTIL_CLEANUP`）でも動かさない。山の Boon は、残る種類なら `kept_boons` に入れ、ほかは指示を終えてから `Step::DiscardBoon` で捨て札に置く。指示の間はどの山にもない。山が空なら捨て札だけを山に戻す。受け入れるカードは山から受けないので、山の道は手順を直接動かすテストだけが通る（`turn.rs` の `boon_tests`）。
- 作っていないもの: ターンのプレイヤーでない人が、Clean-up まで残る Boon（The Field's Gift、The Forest's Gift、The River's Gift）を受けること。この3つの指示は進行中のターンに働くので、`Step::ReceiveBoon` は Boon の名前を示して panic で止まる。受け入れるカードには、ほかの人のターンに Boon を受けるものがない。ほかのプレイヤーが受ける Nocturne の札を足す単位で作る。
- Supply の外の山: `Companion::Pile` の Will-o'-Wisp の 12 枚は、`Pile::in_supply` が偽の山になる。空の山の数、購入の候補、Supply の札を選ぶ答え（`Place::SupplyTops`）は `in_supply` の山だけを見る。
- ターンの終わりの順: Possession のターンで脇に置いた廃棄の札を戻すことは、`TurnEnd` の窓の源（`Source::PossessedTrash`）として、ほかの効果が窓で待つ間だけ並ぶ。答えは Possession のカード番号である。待つ効果がなければ、窓の後で `end_turn` が戻す。
- ログ: 受けた Boon は `Entry::Received` で、両者に見える。
- 符号化: 版 8 には Druid の3つの Boon の列がない。`encode::check_setup` は Druid のある対局を `SetupError::NotEncoded` で拒み、`random_kingdoms` は Druid を引かない（テスト `a_game_with_druid_is_refused_by_the_encoding_and_not_drawn_for_it`）。

### 容量

- `RUNS`: Druid（`plan` 2、`cont` 1）、Will-o'-Wisp（`plan` 5、`cont` 2）、Boon 12 枚の行がある。The Flame's Gift は `trashes` が 1 である。どの3つが出るかは準備で決まるので、上限は 12 枚の全部を数える（`Kingdom::bounded`）。
- {Village} の上限は、Druid を足すと、積みが 5 から 8、保留効果が 0 から 2 になり、場の記録は変わらない。
- 拒む王国: プール 37 の王国 20,000 の山の1つを Druid に替えても、準備が拒む王国はない。`stack_bound` の最大は 314 である（テスト `druid_bounds_and_the_kingdoms_setup_refuses`）。
- 今の札で最も大きい対局は 301 枚である（Will-o'-Wisp の 12 枚、Heirloom の 2 枚、Way の脇の札を含む）。

### 確かめ

- 自己検査のプール 38（`DRUID_POOL`）: プール 37 と Druid。約半分の王国で山の1つを Druid に替え、替えない王国では Way の脇の札の候補に Druid を足す。Druid を持つプールだけが引くので、37 までのプールの対局は変わらない。
- 独立の記録（`DruidRecord`）: 選んだ答えと公開のログから数え、1手ごとに状態と比べる。3つの Boon が変わらず、残りの 9 枚が山にあること。1手のログにある受けた Boon とプレイヤーが、その手で選んだものと等しいこと。得た Will-o'-Wisp が The Swamp's Gift の数（12 枚まで）と等しいこと。The River's Gift を引いた数が受けた数と等しく、次の手札を引いた後に引くこと。Will-o'-Wisp が見せて山札に残した札を、相手の観測が一番上の札として持つこと。同じ手の中で持ち主がその札を引けば（次の手札として引く時と、2回目の使用で引く時）、手札の札として持つこと。引いたのが見せた後かどうかは、行いを起きた順に読んで決める。見せて手札に取った札も同じく手札の札として比べる。数枚を同時に見せる札（Seer）は戻す順が持ち主の秘密なので、一番上は比べない。
- 対局が終わる理由（`ends_for_a_reason`）: Province が空か、カードの種別で Supply に置く山が3つ空であることを、エンジンの山の一覧を使わずに確かめる。どのプールでも、終わった対局ごとに見る。
- 観測の確かめ（`obscheck`）は、Druid の Boon を受けることを見えた出来事として読む。`forgotten` に Druid だけの場合分けはない。

## Werewolf、Hex、State の単位

規則は [cards/nocturne.md](../rules/cards/nocturne.md) の Night フェイズ、Hex、State、Werewolf の項にある。

### 動かし方

- Hex の置き場所: `FateDecks` の `hexes` と `hexes_discard`。Boon の山と同じ 12 ビットの集合で、次の Hex は、めくる時に `Chance` が山から一様に選ぶ（`Hex::take`）。山が空なら、捨て札だけを山に戻す。準備は、王国の札か Way of the Mouse の脇の札に Doom の種別があれば 12 枚を山にする。
- めくる手順: `Step::HexOthers(me)` は、守られた人がいても1枚だけめくり、使用 `me` で守られていない相手に `Step::ReceiveHex { player, hex }` を積む。その下に `Step::DiscardHex(hex)` を置くので、従う間の Hex はどの山にもない。`hex` を持たない `ReceiveHex` は、1人が山の次の Hex を受ける形で、受け入れるカードは使わない。テスト `one_player_receives_the_next_hex_and_it_is_discarded` が手順を直接動かす。
- State: `Tokens::states` のビット。`Step::TakeState` は同じカードの裏の面を外して立て、`Step::ReturnState` は外す。Deluded と Envious は、Buy フェイズの始めの窓（`When::BuyPhaseStart`）の源（`Source::State`）で、返してターンの印を立てる。決定のない必須の源なので、`auto_single` では尋ねない。
- Night フェイズ: 対局の札の種類（王国の山のほか、Heirloom と Supply の外の山の札も数える）に Night がある時だけ、Buy フェイズが `NightPhase` を積む。Clean-up へ進む2つのフレームは Night を終える答えが積む。Night の使用の下に待つフレームは、Action フェイズと同じく決定の1つだけである。
- 観測: 各プレイヤーの State（`Observation::states`）と Hex の捨て札（`Observation::hex_discard`）は両者に見える。Hex の山は、どれが残るかを持ち、順番はどこにもない。
- ログ: めくった Hex は `Entry::Fate`、受けた人は `Entry::Received`、State を取る、返すのは `Entry::State` で、どれも両者に見える。
- 符号化: 版 8 には State の列がない。`encode::check_setup` は Hex のある対局を `SetupError::NotEncoded` で拒み、`random_kingdoms` は Werewolf を引かない（テスト `a_game_with_werewolf_is_refused_by_the_encoding_and_not_drawn_for_it`）。

### 容量

- `RUNS`: Werewolf、Hex 12 枚、State のカード 2 枚の行を足した。どの Hex が出るかは分からないので、上限は 12 枚の全部を数える（`Kingdom::bounded`）。Hex の指示の下には、Hex を捨て札に置く手順が1つ待つので、`stack_bound_of` は Hex の段に 1 を足す。
- {Village} の上限は、Werewolf を足すと、積みが 5 から 7 になり、保留効果と場の記録は変わらない。`State` は大きくならない。
- 拒む王国: プール 38 の王国 20,000 の山の1つを Werewolf に替えても、準備が拒む王国はない。`stack_bound` の最大は 294 である（テスト `werewolf_bounds_and_the_kingdoms_setup_refuses`）。

### 確かめ

- 自己検査のプール 39（`WEREWOLF_POOL`）: プール 38 と Werewolf。約半分の王国で山の1つを Werewolf に替える。Werewolf を持つプールだけが引くので、38 までのプールの対局は変わらない。
- 独立の記録（`HexRecord`）: 選んだ答えと公開のログから数え、1手ごとに状態と比べる。Night に使った Werewolf の指示1回に Hex が1枚で、守られていなければ相手がそれを受けること。まだ出ていない Hex が山にあること。各プレイヤーの State が、受けた Hex の言うとおりであること。Deluded と Envious が持ち主の Buy フェイズの始めに返り、そのターンの印だけが立つこと。Debt で買えるものがない時は、1手が State を返したターンを終えて次のターンで止まるので、返った行いがどのターンのものかは、`Journal` が持つターンの始めの印で分ける（`Journal::latest_turn_seen_by`。札を1枚も動かさない Clean-up は行いを残さないので、境目に使えない）。Deluded を返したターンに Action を買わず、Night に財宝も購入もないこと。終わった対局の点から、Miserable が 2 点、Twice Miserable が 4 点を引くこと。Haunting で戻した札を相手が知らず、Famine の後の山札の位置を誰も知らないこと。Hex が尋ねている間、その Hex が捨て札の山にないこと。Replace や Develop が Cursed Village を山札の上に獲得した時は、Hex の後に見えるまま置かれた札だけは、置かれた所にあると知られてよい。使用と使用の間に、脇に置いたままの札がないこと。
- Locusts と War が廃棄した札は、答えが名指さないので、ログから数えて Tomb のトークンの記録（`TrashRecord`）に足す。
- 観測の確かめ（`obscheck`）は、めくった Hex を見えた出来事として読む。Famine が混ぜて戻した札は、ほかのシャッフルした札と同じく忘れてよい（「知っていることと忘れること」）。

## Menagerie のカードの単位

規則は [cards/menagerie.md](../rules/cards/menagerie.md)。動かすのは Horse と、Supplies、Groom、Scrap、Hunting Lodge、Paddock、Barge である。Event と Exile は動かさない。Way は、上の Way of the Mouse のほかに、札を使わない Mole、Owl、Ox、Rat、Sheep、Squirrel、Otter、Pig、Monkey、Mule、Goat、Horse、Butterfly を動かす。

- 札を使わない Way: 自己検査のプール 48（`WAYS_POOL`、プール 41 の札と Seaside の 13 枚と 6 つの Way）が引く。独立の記録（`WayRecord`）は、Way を選んだ時の状態から、Action、Buy、コイン、手札の枚数、Way of the Rat の写しの山の枚数を数え、Way 自身のものでない次の決定で比べる。Way of the Squirrel が足す 2 枚は、次の手札の枚数で比べる。
- `WayRecord` が読まないもの: Trait が指示をもう一度たどる使用の中の Way、ターンか Clean-up をまたいだ後の値、廃棄置き場、相手の区画、Way of the Rat の写しの行き先、Way of the Butterfly が獲得した札の行き先。
- 札を使わない Way の使用は、ログに Way の名前を書かない（札の使用だけを書く）。どの Way を選んだかは公開なので、ログに足すのは後の単位の仕事である。
- Inheritance のトークンの下の札の使用には、Way の選択を出さない。規則からの逸脱で、Q-0128 に書いてある。
- 札を山に戻す Way: Horse と Butterfly は、使った札を `Plan::to_pile` で戻す。戻せるのは、その使用のまま場にあり、山のある札だけである（`State::can_return`）。王国に Action の Duration の山と札を使い直す札（`setup.rs` の `REPEATS`）があると、この2つは準備で拒む（理由は [seaside.md](../rules/cards/seaside.md) の「場を離れた Duration」）。札を使う札を足す時は、テスト `every_card_that_plays_cards_is_known_to_repeat_or_not` が仕分けを求める。
- 自己検査のプール 62（`WAYS_B_POOL`）: プール 58 と Otter、Pig、Monkey、Mule、Goat、Horse、Butterfly。`WayRecord` が Otter、Pig、Monkey、Mule、Horse の値を数え、`MovingWays`（`selfcheck/menagerie.rs`）が、Goat の廃棄と Butterfly の提示と獲得が尋ねられること、獲得がちょうど 1 コイン高いこと、戻した札が山にあって場にないことを確かめる。戻した札は、Horse の山、Will-o'-Wisp、Island のマット、Reckless の各記録にも数える。
- 7つの Way の容量と拒む王国: {Village} の上限に足すのは Horse の積みの 1 だけである。Way のないプール 58 の王国 9,865 のうち、Horse と Butterfly はそれぞれ 1,185 を準備で拒み、ほかの5つは拒まない（テスト `plain_way_bounds_and_the_kingdoms_setup_refuses`）。

- Horse の山: Will-o'-Wisp と同じ `Companion::Pile` で、Supply の外の 30 枚である。どの札が連れてくるかは、札の `COMPANIONS`（`horse::BRINGS`）だけが言う。何枚の札が連れてきても、準備は山を1つ置く。Horse は `Step::MoveThis`（`Plan::to_pile`）で場から山に戻り、場にない札は戻らない。
- 後のターンの効果: Barge は次のターンの効果を決定の後で登録するので、使用の時の `Hook::lasts` を決定（`barge::Timing`）が持つ。場にない Throne Room がした2回目の使用は、登録しない（Q-0020）。
- Scrap の利益は、カードの項の順に1つずつ選ぶ。利益の組ごとに道は1つである。
- 容量: {Village} の上限（積み、保留効果、場の記録）は (5, 0, 1) で、1枚ずつ足すと Supplies (6, 0, 1)、Groom (7, 0, 1)、Scrap (9, 0, 1)、Hunting Lodge (6, 0, 1)、Paddock (7, 0, 1)、Barge (6, 2, 11) になる。プール 47 の王国 20,000 は準備が全部受け入れ、最大は (279, 14, 115) である（テスト `menagerie_bounds_and_the_kingdoms_setup_refuses`）。`State` の大きさは変わらない。
- 自己検査のプール 47（`MENAGERIE_POOL`）: プール 40 と Supplies、Groom、Scrap、Hunting Lodge、Paddock、Barge。10 山を 52 種から引く。40 までのプールの対局は変わらない。
- 独立の記録（`MenagerieRecord`）: Horse の山の枚数を、公開のログの使用と選んだ答えから数え、1手ごとに状態と比べる。Scrap が利益を尋ねる回数は、廃棄した札のコストを札の表と Cheap から数える。Scrap、Groom、Paddock、Hunting Lodge が増やす Action、Buy、コイン、Silver は手ごとに比べる。Groom が獲得した札の種別で足すものは、獲得の窓（Port の山など）が閉じた後に数える。Hunting Lodge で手札を引き直した時は、引き直しの直後の手札の枚数が、5 枚か、手札と山札と捨て札にあった枚数の少ない方であることを確かめる。引いた枚数と、まわりの使用（Vassal の Reckless の2回目など）が後で足せる手は比べない。
- Barge の次のターンの選択は `OwedRecord` が数え、始まったターンの Buy と手札の枚数を比べる。

## Adventures の10枚の単位

規則は [cards/adventures.md](../rules/cards/adventures.md)。Treasure Trove、Artificer、Magpie、Trade（Event）、Dungeon、Amulet、Guide、Transmogrify、Distant Lands、Miser を足した。

- カーネルに足したもの: 手札の札を酒場マットに置く動詞（`Move::ToTavern`、`Step::HandToTavern`、記録の `Verb::ToTavern`。公開）と、酒場マットにある分だけを数える得点（`Behavior::SCORES_ON_MAT`）。`State` の欄は増やさない。
- `build.rs` は、Victory でもある Reserve（Distant Lands）には `TRIGGERS` を求めない。呼べないためである。
- Treasure Trove は「財宝をまとめて使う」に入れない（Q-0105）。
- 自己検査のプール 46（`ADVENTURES_A_POOL`）: プール 40 と上の10枚。46 より小さいプールの対局は変わらない。Trade は、プールにある時だけ、Tomb の後にランドスケープとして引く。
- 独立の記録: Dungeon と Amulet の次のターンの効果は `OwedRecord` が数える。すぐに与える分は `AdventureRecord` が、選択から数えてステップの結果と比べる（Treasure Trove の2回の獲得、Trade の Silver（廃棄した札の問いが全部終わった後に比べ、廃棄した札やその窓が獲得した Silver を `Beside` に尋ねて足す）、Artificer のコスト、Transmogrify の上限、Amulet のコインと Silver、Miser の酒場の Copper とコイン）。Distant Lands の点は、点の数え直しが足す。
- ターンの始めの窓の手札の枚数は、`OwedRecord` が窓の選択（保留効果と呼び出しの順、Amulet の答え、Transmogrify の獲得、廃棄した Rats の引き、廃棄に答えて捨てた Market Square）を順にたどって数え、窓が閉じた時の枚数と比べる。どの窓も比べる。自動の答えは、そのターンの開始を読むより先に記録へ届き、1回のステップが2つのターンの窓を含むことがあるので、選択はターンの番号ごとに持つ（`frame.rs` の `Auto::number`）。
- 記録が言えないこと: Amulet と Miser のコインは、手札から直接使い、ほかの使用が待っていない時だけ比べる。
- 大きさ: プール 46 の 20,000 王国（種 0 から 19999、一時の測定テスト）で、断った王国は 0、`stack_bound` の最大は 275（`STACK_CAP` は 800）。

## 持ち主のあるランドスケープの単位

規則は [cards/renaissance.md](../rules/cards/renaissance.md) にある。動く札は Barracks、Fair、Sewers、Flag Bearer と Flag、それに `Live::Held` の Artifact を確かめる Key（どの札も与えないので対局には出ない）である。

- Project: 買うと、買った人の `Tokens::projects`（ランドスケープの番号のビット）にキューブを置く。1人は対局で2個まで、同じ Project には1個である。ログは `Entry::Bought`。窓は、その時点を聞くランドスケープのトリガーのうち `Live::Owned` を、キューブを置いた人の窓にだけ並べる。表には写さない。
- Artifact: 持ち主は `Landscapes::artifacts` の1欄（誰もいないか1人）。`Plan::take_artifact` の手順が持ち主を書き、持ち主が変わる時だけ `Entry::Took` をログに出す（Q-0430）。1つの効果で2人が順に取れば、後に処理した人に残る（Q-0431）。能力を持つ Artifact は State と同じ `Live::Held` で聞く。Flag は窓を持たず、Clean-up の引きが持ち主を読む。
- Sewers: 廃棄の窓の任意の源で、選ぶと手札から1枚を `Plan::trash_unheard` で廃棄する。その廃棄の窓には Sewers だけが出ない。
- 積みの上限: Sewers が廃棄した札の能力が、獲得した時に廃棄する札を獲得できると、その廃棄で Sewers がまた働く。`Kingdom::sewers_bound` は、そういう獲得をできる札と、獲得される札の枚数の少ない方を段の数にする。段ごとに別の札を使うので、この値は一本の積みに一度だけ現れる。`Kingdom::gain_bound_with` は、連鎖する獲得の能力がいくつあっても、Cheap の Souk が何枚重なっても、1回だけ足す。Cursed Village は War か Locusts でだけ廃棄し、解いている間の Hex はどちらの山にもないので、段には2枚まで数える。廃棄の能力を持つ札が何を獲得できるかは `TRASH_GAINS` にあり、テスト `every_card_that_hears_a_trash_says_what_it_gains` が、載っていない札と、書いた範囲の外を獲得する札で落ちる。
- 自己検査の独立の記録は `selfcheck/owned.rs` で、ログと選択だけから、キューブ、Flag の持ち主、次の手札の枚数、ターンの始めの +Action と +Buy、Sewers の回数を数える。
- 自己検査のプール 66（`OWNED_POOL`）: プール 52（Intrigue）の札、プール 44 で足した 9 種、Ducat と、Flag Bearer、Barracks、Fair、Sewers。

## Ally と Favor の単位

規則は [cards/allies.md](../rules/cards/allies.md) にある。動く札は Underling（Liaison）と、Ally の Cave Dwellers、Circle of Witches、Trappers' Lodge、Coastal Haven である。

- 準備: Liaison のある対局には Ally がちょうど1枚ある。Liaison は、何種類かの札でできた山の中の札と、Way of the Mouse の脇の札も数える。足りない時、余る時、2枚ある時は `SetupError::Ally` が札の名前で断る。各プレイヤーは Favor 1 で始める。Importer のある対局では、合わせて 5 で始める（`Kingdom::first_favors`）。
- Favor: `Tokens::favors` の数で、公開である。増やすのは `Plan::add_favors`、払うのは `Plan::spend_favors` で、使い道は Ally だけである。Possession のターンも、数は持ち主のものである。
- Ally: `Live::Table` の任意のトリガーで、`WANTS` が `State::favors` を読み、払える人にだけ並ぶ。1つの窓で1度だけ選べる。何度でも使える Cave Dwellers は、1度選んだ後に自分で「もう1つ払うか」を尋ねる（Q-0490）。払った後に、することがなくてもよい。
- `When::ActionResolved` は、それを聞く Ally のある対局では、Treasure の使用、置いたまま使った札の使用、Royal Carriage の使い直しの後にも開く。その窓（`About::InPlace`）は Ally だけを出し、酒場マットの札は出さない（`Window::for_an_ally`）。
- `When::HandCleanup` は、手札を捨てる直前の時点で、それを聞く Ally のある対局だけで開く。`Plan::keep_selected` が印を付けた手札は、`Move::Cleanup` が手札に残す。Possession のターンでは、手札を見て選んだ相手は、残った札を知ったままである。
- 積みの上限: 使い直しは Ally の窓を下に残すので、使用を聞くランドスケープがある時（`Kingdom::landscape_hears`。窓を開く側の `turn::landscape_hears` と同じ問い）、`Kingdom::under_levels` が Royal Carriage の1枚に1段を足す（テスト `an_ally_that_hears_each_play_adds_a_window_for_each_replay`）。
- 自己検査の独立の記録は `selfcheck/favors.rs` で、選択と、各決定が出す選択肢と、ログから、払った Favor が買ったものを1度ずつ確かめる。スタックから読むのは、見ている間デッキの脇にある札の数（`apart`）だけである。払える人に Ally が出ないまま時点が過ぎたことも、4枚のどれについても報告する（`not_offered`）。Favor の数は `TokenRecord` がほかのトークンと一緒に数える。
- 自己検査のプール 72（`FAVOR_POOL`）: プール 63（`VILLAGE_POOL`）の札、Baker と、この5枚。

## Dark Ages の単位

Altar、Armory、Count、Forager、Ironmonger、Junk Dealer、Poor House、Sage、Scavenger、Storeroom、Vagrant、Wandering Minstrel。カーネルに足したのは小さいものだけである。

- コインを減らす手順（`Counter::LoseCoins`、0 で止まる。Poor House）。払える Debt がある時は、減らす前に返すかを尋ねる（`MayAct`、「Overlord と Debt の単位」）。
- ある区画の札の種類をたどる読み（`State::each_kind`。Forager、Poor House）。
- 手札全部の一度の廃棄（`Plan::trash_hand`。Count）。全部の札が動いてから、1つ目の廃棄の窓が開く（Dominion-Rules-DarkAges の PDF 3 ページ目、6 ページ目）。廃棄した Rats が引いた札は手札に残り、手札と一緒に廃棄した Market Square は反応できない。
  - 窓の積み方: 手札の枚数には、使える上限がない。そこで、自身のトリガーを持たない札の窓は、種類ごとに1つのフレーム `EngineFrame::WindowEach` にまとめる。このフレームは、窓を1つ開き、残りの枚数を持ってその下で待つ。自身のトリガーを持つ札（Rats など）の窓は1枚ずつ積み、上に置く。どの廃棄でも同じ形で積む。
  - 上限: `RUNS` の行の `trashes` は `HAND`（手札全部）で、`Kingdom::trash_windows` が、同時に立つ窓を対局の種類から数える。自身のトリガーを持つ種類は山の枚数、ほかの種類は 1、それに開いている窓の 1 を足す。廃棄で働くものがない対局では窓を積まない。
  - Throne Room などで2回使う時は、1回目の廃棄の窓が全部終わってから、2回目の指示が始まる。2回目が廃棄するのは、1回目の窓で引いた札である。Tomb は札1枚ごとにトークンを1つ与える。払える Debt がある時は、Tomb の窓で先に Debt を払うかを尋ねる。1枚目の窓で尋ねる時には、手札の全部がもう廃棄されている。
- 表にした札のうち選んだ位置の札を、一度に捨てる手順（`Plan::discard_from_top`。Wandering Minstrel）。ルールブックは捨てる順をプレイヤーに任せる（Q-0009）ので、ほかのまとめて捨てる札と同じく一緒に捨て、一番上は `Chance` が決める。
- 表向きの脇の群から手札へ加える手順（`Plan::aside_to_hand`。Sage）。
- Ironmonger は、表にした札を山札の上に戻した時、その札の種類の指示の前に `put_back` を書く。Victory なら、引くのは戻したその札である。

**見つかるまで1枚ずつめくる札の形。** Sage は、`reveal_top` で1枚を山札から表向きの脇の群へ動かし、欲しい札なら `aside_to_hand` で手札に加え、違えば次をめくる。終わりに `discard_aside` で残りを一度に捨てる。`reveal_in_place` で山札の上に置いたままめくる形は使わない。めくるたびに `Looked` のフレームが1つ残り、山札の枚数だけ積まれるからである。脇へ動かす形は、めくる回数によらずフレームが同じ数で、積みの上限は行の `cont` の 3 で足りる。War も同じ形である。

- Hunting Party と Farming Village は、この形のまま書ける。
- Rebuild は、見つけた札を脇の群（`Loc::Aside`）から廃棄し、残りを捨てる。
- Golem は、見つけた2枚の Action を、使う前に脇の群から別の場所へ動かす必要がある。脇の群は1人に1つで、1枚目の Action が Sage なら、その `discard_aside` が2枚目も捨てるからである。
- `discard_aside` は、群の全部が捨て札に移った後で、捨てた時に働く札の窓を1枚ずつ開く。

Shelters はこの単位にない。これらの札の対局も初期デッキは Estate である。使うかどうかは王国を作る側が決めて渡す設定（`Kingdom::shelters`）で、エンジンは確率を持たない（[cards/dark_ages.md](../rules/cards/dark_ages.md) の「Shelters と初期デッキ」）。準備は今、この設定のある王国を拒む。

確かめは自己検査のプール 43（`DARK_AGES_POOL`、プール 38 とこの 12 枚）。`TrashRecord` は Count の手札の廃棄を、選んだ時の手札の枚数として数える。Wandering Minstrel の戻す順は、ほかの並べ戻しと同じ `PlaceKnown` が決める。戻す札が2種類以上なら、相手は、その位置にどの札があるかを忘れる。卓の相手は、並びを知らなくても、どの札が戻ったかを知っている（Q-0072）。観測は位置ごとに札を持つので、「この2枚が上の2つのどちらか」を表せず、エンジンの相手の知る情報は本来より少ない。戻す札が1種類なら順が1つなので、尋ねず、忘れない。`dark_ages_differs` は、その順を選んだ手の後に相手が上の札を知らないことと、公開した札が山札に混ざって戻らないこと（その手で受けた Famine を除く）を比べる。Forager のコインは、札と別の読みで廃棄置き場の財宝の種類を数え直して比べる（`forager_differs`）。比べるのは `auto_single` を切った対局で、手札が2枚以上あり、ほかの使用が下で待っていない時だけである。`counted_coins_differ` は、`auto_single` を切った対局で、Storeroom の2回目の捨てで増えたコインを公開のログの捨てた枚数と比べ、Poor House の後のコインを、ログが見せた手札の Treasure の枚数から数え直して比べる。Debt があって減る前に尋ねたら、使った手では 4 コインだけが増え、「続ける」の手で手札の Treasure の枚数だけ減ることを比べる。尋ねるはずの時に尋ねなければ落ちる。比べるのは、ほかの使用が下で待っていない時だけである。

## 符号化の行の単位

行は、Debt、Way と脇の札、Event と各プレイヤーのトークンの下の札、山の Trait、進行中のターンの残り（Action、Buy、コイン、Potion）と種類と使用の数、Project のキューブと Artifact の持ち主、決定の途中（選んだ札、先の答え、残りの使用）、相手が知っている自分の札を持つ。学習側が遊べるのは、`encode::check_setup` が通す王国である。`VERSION` は 8 である。符号化の設計と欄の表は [batch-and-python.md](batch-and-python.md) の「版 8」の節にある。

### 決めたこと

- 観測の読み手はどれも公開の状態をそのまま返し、`State` の欄は変えない。行のための読み手は、`Observation::debt(p)`、`Observation::landscapes()`、ターンの読み手（`actions`、`buys`、`coins`、`potions`、`bought`、`outpost_turn`、`possessed_turn`、`previous_turn_same_player`、`outpost_played`、`no_action_buys`、`envious_treasure`、`cleanup_draw`、`plays`）である。ターンの種類は2つの真偽の読み手にした。`TurnKind` は crate の外に出していない。
- 区画は Possession の廃棄置き場の 2 つ（`Zone::PossessedTrash`）を含む 16 である。行は 3,458 個である。
- `check_setup` が拒むランドスケープは、勝利点トークンを与える Tomb、Dominate、Ritual、Wedding、Salt the Earth と、山の欄がない Obelisk である。
- ランドスケープのために合法手の欄は足さない。Way の選択は、ターンの構造が `step` 2 で尋ね、合法手は Stop と Way のカード番号の 2 つである。Event を買う答えは、Buy の決定の合法手にカード番号で並ぶ。どちらもテストが行で確かめる。

### 速さ（`actor_row` の中央値）

`cd engine && cargo run --release --locked --example speed -- state 33 3000 40 <種>`（種は 20261220 から 20261222。版 2 の組み立てと版 3 の組み立てを交互に3回、共有のマシンで負荷平均は約 60）の中央値は、`encode` が版 2 で 1,406.9 から 1,431.2 ns、版 3 で 1,437.9 から 1,454.4 ns、`actor_row` が版 2 で 2,063.5 から 2,097.5 ns、版 3 で 2,109.6 から 2,122.5 ns である。版 4 で広げた山札の位置の欄（1人 320 から 832）の費用は、`encode::DECK` だけを 320 にした木と今の木を交互に5回、`speed -- state 31 5000 40 <種>` と `speed -- play 31 6000 1 <種>`（種は 1 から 5、負荷平均は約 13）で測った。中央値は、`encode` が 1,431.2 から 1,455.0 ns（1.7 パーセント）、`actor_row` が 2,173.5 から 2,199.6 ns（1.2 パーセント）になった。同じ木の5回の幅（1割）より小さい。行を書かない対局の速さは、1スレッドで毎秒 81.1 万から 81.8 万決定で、差がない。学習（First Game、256 行、128 手、torch 1 スレッド、6 更新のうち後の5回の中央値を5回）は、1更新の対局集めが 0.476 から 0.484 秒（1.6 パーセント）、更新が 1.22 から 1.27 秒（回ごとの幅は 0.96 から 1.32 秒）になった。学習の値と、版 3 で保存した checkpoint からの続きの値は、両方の木で同じである。`encode` はターンの欄を最後に書く。種類ごとの区画の前に書くと、`actor_row` が 4 から 8 パーセント遅くなった。原因は調べていない。`landscapes` の欄の長さは、エンジンの一覧の容量 6（`MAX_LANDSCAPES`）で、`Inline::push` が超えれば止まる。

### 後の作業

- 見る人のログ（`view.rs`）は行に入れない。形が学習側の作りに依る。
- 待っている追加ターンの列と、待っている効果は行にない。一覧は batch-and-python.md の「版 8 が持たないもの」にある。
- Way の選択が、どのカードのプレイについて尋ねているかは、行にない（フレームの欄）。

## 得点だけの Landmark の単位

規則は [cards/empires.md](../rules/cards/empires.md) の各項にある。動かすのは Bandit Fort、Fountain、Keep、Museum、Obelisk、Orchard、Palace、Tower、Triumphal Arch、Wall、Wolf Den である。

- 得点: Landmark は `Behavior::SCORE` だけを持つ。`turn::score` が、対局の Landmark ごと、プレイヤーごとに1回呼ぶ。種別は印刷のもので読む（終了時は誰のターンでもないので、Inheritance の Estate は Action でない）。得点は 0 より下になる。
- Obelisk の山: 準備が、王国の Action の山と Ruins の山から1つを `Chance::fate`（`FateDeck::ObeliskPiles`、番号は王国の中の山の順、Ruins は最後）で引き、`Landscapes::obelisk` に山の種類で持つ。全員に見える（`Observation::obelisk`）。Action の山がない王国では持たない。分割された山と Castle の山は、山の全部の種類を `State::owned_of_pile` で数える。Ruins の山も同じである。
- 符号化: 版 8 の行には Obelisk の山の欄がないので、`encode::check_setup` は Obelisk のある対局を拒む。ほかの 10 個は `landscapes` の欄だけで通る。
- 容量: `RUNS` の行はどれも 0 で、上限も拒む王国も変わらない。
- 自己検査のプール 57（`LANDMARK_POOL`）: プール 52 とこの 11 個。王国を引く最後に、Tomb と合わせて 2 つまでの Landmark を引くので、ほかのプールの対局は変わらない。
- 独立の記録（`selfcheck/landmarks.rs`）: 区画ごとに数えた持ち札と Supply の枚数から点を数え直し、終了の得点と比べる。Obelisk の山が Action の Supply の山であることも確かめる。

## Prosperity の単位（その1）

規則は [cards/prosperity.md](../rules/cards/prosperity.md) の各カードの項にある。動かすのは Worker's Village、Monument、Bank、Expand、Bishop、Rabble、City、Magnate、Vault、Anvil、Forge、King's Court である。

### 動かし方

- 足した手順は、`Step::AsideToDeck`（脇の札を山札の上へ戻す。見せて戻すか、持ち主だけが知って戻すか。動きは `Move::AsideToDeck`）とである。Rabble は公開した Action と財宝を1回の `Step::DiscardAside` で捨てる。残った札が1種類なら見せて戻す。2種類以上なら、脇に表向きのまま持ち主が一番上の札を選び、その答えで全部を持ち主だけが知る形で一度に戻して（選んだ札を最後に置く）、2枚目からは `Step::PlaceKnown` で決める（脇の組が1枚ずつ減ると、使った側に先に戻した札が分かる。frame は相手の知らない札を持てない）。使った側の観測は、一番上を選ぶ間は公開した札を持ち、戻した後は位置を不明にする（Q-0270）。
- 数える札（Bank、City、Magnate、Forge）は、状態の読み手 `State::count_of`、`only_kind`、`selected_coins` を使う。
- Forge の獲得の決定は、廃棄した札のコインの合計をフレームの公開の欄に持つ。Expand の上限と同じ扱いである。
- King's Court は、Throne Room と同じ `Plan::play` に回数 3 を渡す。
- 符号化: Monument と Bishop のある対局は、勝利点トークンの列がないので `encode::check_setup` が拒む。
- Anvil と Bank は `Autoplay::Unsafe` で、まとめて出すモードは出さない。

### 容量

- `RUNS` に 12 行を足した。
- Forge は手札を全部まとめて廃棄できるので、Count と同じく `trashes` を `HAND` とする。窓の積み方（自分のトリガーを持つ札は1枚に1つ、ほかは種類ごとに1つの `WindowEach`）と、その枚数の上限（`Kingdom::trash_windows`）は「フレームの積み」の項にある。
- King's Court のある王国は、1回の使用を3回まで数える（`waiting_bound`）。King's Court は `pins` が 1 である。
- プール 53 の王国 20,000 個に King's Court を必ず入れても、setup は1つも拒まない。受け付けた王国の積みの上限の最大はテストが出力する（`cargo test --release --lib prosperity_bounds -- --nocapture`）。

### 確かめ

- 自己検査のプール 53（`PROSPERITY_POOL`）: プール 42 と 41 の札の全部と、この 12 枚。52 までのプールの対局は変わらない。
- 独立の記録（`ProsperityRecord`、`selfcheck/prosperity.rs`）: Monument と Bishop の勝利点トークンを選択とログから数える（比べるのは `TrashRecord`）。Bank のコインを場の財宝の印刷された種別から、Monument、Worker's Village、City、Magnate のカウンターと手札の枚数を、札の宣言と別に書いた値から比べる。Expand、Anvil、Forge の獲得のコストと、Vault のコインと、Rabble が公開させた札のうち捨てた札を、ログの札から比べる。

## 使うトークンと支払い

持ち物は `Tokens` にある。`coffers`、`villagers`、`favors` は `u16` の数で、-1 Card、-1 コイン、旅トークンは `marks` の1ビットずつである。どれも公開で、観測はそのまま持つ。Possession のターンも、持ち主は変わらない。

- 増やす、置く、裏返す: `Counter` の手順。カードの動詞は `add_coffers`、`add_villagers`、`remove_coffers`（コインを得ずに取り除く）、`give_minus_card`、`give_minus_coin`、`flip_journey`（`card.rs`）。読むのは `State::coffers`、`villagers`、`has_minus_card`、`has_minus_coin`、`journey_face_down`。
- 使う手: `Frame::legal` が、決定自身の合法手の後に、Villagers（Action フェイズの決定だけ）、Coffers（`turn::offers_coffers`）、Debt の順で足す。`Choice::is_token_move(kind)` が、決定を進めずに状態を変える手かを言う。自己検査の記録は、この関数でこれらの手を飛ばすか数える。
- コインを得る所は `turn::gain_coins` の1つで、-1 コインのトークンはそこが読む。
- -1 Card のトークンは `Step::Draw` が読む。シャッフルを求める前に外すので、窓の下で手順がもう一度動いても2度は効かない。何枚かになるまで引くカードは `Plan::draw_up` を使う（Library、Jack of All Trades、First Mate、Way of the Owl）。見た札を手札に加えるのは引くことではないので `Plan::take_looked` を使い、トークンは残る（Catacombs）。3つの区別は `Drawing` にある。引いた札を公開するカードは、トークンの下では公開する札がない（Chariot Race）。
- Villagers が出るのは Action フェイズの決定だけで、札の解決中の決定には出ない。解決中に未使用の Action の数を読む札は、受け付ける札にない。そういう札を受け付ける時に、この決まりを終わらせて、解決中の決定にも出す。
- Baker のある対局は、準備で各プレイヤーが Coffers 1 を持つ（`setup.rs`）。
- 合法手の上限: 種類 63、ランドスケープ 6、モード 8、Stop の 78 で、`Legal::MAX`（128）は変わらない。
- 独立の記録（`selfcheck/tokens.rs` の `TokenRecord`）: 使う手と公開のログから、各プレイヤーの Coffers と Villagers（得た数から使った数を引く）と、-1 Card のトークン（Relic の後に置かれ、引いたら外れる）と、-1 コインのトークン（Ball の購入で置かれ、コインを得たら外れる）を数え、1手ごとに状態と比べる。トークンの下で1枚だけ引く指示と1コインだけ得る指示は、ログに何も残さずにトークンを外す。そのため、それを行うカードを記録が自分の表に持ち（必ず引くもの、引くかもしれないもの、相手に引かせるもの、コインを与えるもの）、その手に引きもコインも表のカードもないのに消えたトークンと、外れるはずの手の後に残ったトークンを誤りとする。山札も捨て札も空のプレイヤーは、どの引きもログに出ないので、その間は消えても誤りとしない。Way の脇の札でコインを与えるのは Way of the Sheep だけで、使うと -1 コインのトークンは必ず外れる。
- Renaissance と Guilds の10枚（Candlestick Maker、Plaza、Butcher、Lackeys、Spices、Silk Merchant、Recruiter、Sculptor、Villain、Priest）: 獲得と廃棄で得るトークンは、その手を行った人のものである。Butcher が取り除く数は、廃棄とその効果の後に 1 個ずつ聞く（もう1個か、ここまでか）。Priest は「このターンに廃棄のたびに働く効果」を行の欄が持たないので、`check_setup` が拒む。10枚の Coffers と Villagers は `TokenRecord` が `selfcheck/coffers.rs` で数える。自己検査のプール 73（`COFFERS_POOL`）は、プール 52 にこの10枚と Sewers、Watchtower、Baker、Ducat を足す。
- 手札とコインを数えるほかの記録は、`coins_due`（この手で得るはずのコイン）、`cards_due`（引くはずの枚数）、`next_hand`（次の手札の枚数）の3つで、手の前の状態とその手のログからトークンの分を引く。カードの単位が枚数やコインを数える記録を足す時も、これを通す。Way の数、始まりの窓の持ち越し、次の手札の Druid と Squirrel の分も同じである。

## 使用ごとの脇の群の単位

動かすのは Archive、Gear、Crypt である。形は「マット、待つ効果の脇の札、「この札」」の 2、上限は容量の表にある。

- 自己検査のプール 60（`GROUP_POOL`）: プール 52 の札とこの3枚。
- 独立の記録（`GroupRecord`、`selfcheck/groups.rs`）: 公開のログから、使用ごとに置いた枚数を数え、Archive は使った時に1枚、ターンの始めごとに Archive と Crypt は1枚、Gear は全部を返すと数えて、区画の群ごとの枚数、ターンの始めに待つ効果の数、その札が場にあることと比べる。置いた枚数の上限（Archive 3、Gear 2）と、Crypt が置いた札の種別も見る。札を場に出した使用の群が、その札が場にあるまま戻す効果を失えば、誤りとする（場にない Throne Room が使い直した分は、札が場にあっても失う）。ターンの始めに手札が何枚増えたかは `OwedRecord` が比べる。

## 順のある山

分割された山と Castle の山は、札の種類が下から上へ並ぶ1本の列である（`zones.rs` の `Column`、`Supply::columns`、山は `PileOrder::Column`）。動くのは Settlers/Bustling Village、Patrician/Emporium、Castle、Ruins、Knights の5つで、表は `setup.rs` の `COLUMN_PILES` にある。

- 列は1枚ずつ持つ。戻した札は一番上に載り、同じ種類が離れて並ぶことがある。種類ごとの枚数（`Supply::counts`）は列の札も数える。
- 山の種類は隣り合う `Slot` を持つ。山の名前は、始めに一番上にある種類である（`State::pile_of`）。Trait と Obelisk はその名前の山に付き、全部の種類に働く。
- 「山が差し出す種類」は一番上の札だけである（`State::in_supply`）。購入の候補、Supply の札を選ぶ答え、Way of the Horse と Butterfly の戻し先の後の獲得は、ここを通る。札の名前を指す呼び出し側は、種類を指したままでよい。
- 山そのものの種別が要る所（準備の Trait と Obelisk）は `State::pile_types` を読む。Castle の山は Victory・Castle で、Action の山でも Treasure の山でもない。
- 分割された山と Castle の順は公開である。`Observation::pile` が上からの順を返し、二つの世界の検査は順の違いを公開の違いとして比べる。サンプリングは列をそのまま写す。
- 符号化: 版の行に列の順の欄がないので、`encode::check_setup` はこの5つの山のある対局を、山の名前の札（Ruins は Cultist）と欄を挙げて拒む。山が空でも拒む。
- 次の版の行に要る欄は、どの山にも同じ3つである。(1) 知られている札を上から並べた種類の列（`Observation::pile`、16 枚まで）、(2) その下の裏向きの枚数、(3) 裏向きの札でありえる種類ごとの枚数（どちらも `Observation::face_down`）。分割された山と Castle は (2) と (3) が 0、Ruins と Knights は (3) の和が (2) 以上（Knights は等しい）、Loot は (1) が空になる。1種類の山は今の枚数の欄で足りる。順が分からないことは (3) が枚数だけで順を持たないことで表れ、札ごとの欄は要らない。
- 使った順: Reckless がこの山に付くと、札は使った順に1枚ずつ戻る（Q-0420）。場の記録の番号は空いた一番小さいものを使い回すので、使った順ではない。そこで、この山の札の記録の番号だけを、使った順の列（`InPlay::order`、16 個まで）に持つ。順が要るのはこの山の札だけなので、全部の記録（256 個）に番号を足すより小さい。列に載る記録は数にまとめない（`Zones::pinned`）。観測は列を写し、`canonical_records` は番号だけを付け替える。Reckless がこの山にない対局では列は空で、使った順だけが違う2つの局面は等しい。
- 裏向きの札のある山（Ruins、Knights）: 列は両方が知っている札だけを下から上へ持ち、その下の裏向きの札は枚数（`Column::hidden`）だけを持つ。何がどの順にあるかは、どこにも持たない。`Supply::counts` は、そこにありえる札の全部を数える（Ruins は 5 種を 10 枚ずつの 50 枚、Knights は 10 枚）ので、裏向きの札の候補は `counts` から列の札を引いたものである（`Zones::face_down`）。残りの枚数は `Zones::left_in_pile` で読む。
- 札をめくる: 知っている最後の札が山を離れると、その移動の中で `Zones::uncover` が `Chance` に次の札を求める（`DrawKind::Pile`）。同じ効果の2度目の獲得は、もう次の札を見ている。記録には `Event::TurnedUp`、両方の公開のログには `Entry::TurnedUp` が載る。準備で並べるのと 1 枚ずつ選ぶのが同じ分布になることは、`setup.rs` のテスト `card_by_card_is_the_distribution_of_one_shuffle` が、始めの2枚の全部の組で確かめる。
- 裏向きの札の観測: `Observation::pile` は知っている札を上から、`Observation::face_down` は裏向きの枚数と、ありえる札を返す。順は誰も知らず、どちらも言わない。サンプリングは列と枚数を写し、次の札はその局面の `Chance` が選ぶ。
- 裏向きの札の漏れ: 二つの世界の検査は、組の半分で、めくる札を世界ごとに別に引く（`WorldChance::piles_differ`）。その2つは一番上の下だけが違い、見る側が見分けてよいのは札がめくられた時である。公開として比べるのは、裏向きの札のある山では一番上の札と枚数だけなので、エンジンが次の札を早く決めて観測かログに出せば落ちる（変異 `the_next_card_of_a_pile_is_known_too_early`）。
- 一番上も見えない山（Loot）: 札が Loot を獲得する対局にだけある、Supply の外の1つの山で、15 種を2枚ずつ持つ（`card::LOOT`）。列は戻した札だけを持ち（`Column::covered`）、ふだんは空で、`Zones::uncover` は何もめくらない。獲得の手順 `Step::GainTop` は山を指し、`Zones::turn_up_top` が、知っている札がなければ `Chance`（`DrawKind::Pile`）で残りの全部から1枚を選び、すぐにふつうの獲得が取る。だから窓と `Outcome` は札を持ち、公開のログは獲得の行だけが札の名前を言う（`Entry::TurnedUp` は載らない）。どこにも順がないので、山の順だけが違う2つの局面は同じ値になる。15 種が全部動くまで、Loot を獲得する札は `Kingdom::on_trial` だけが受け付け、行は `LOOT_RUNS` にある。`Kingdom::from_names` は `SetupError::LootsMissing` で拒み、足りない2枚の名前を返す。その2枚は支払いだけが動く。Jewels には、待つ効果が自分の札を場から山札の下へ動かす手順が、Puzzle Box には、ターンの終わりに戻る脇の群が要る。
- Loot の上限（テスト `loot_bounds_and_the_kingdoms_setup_refuses`、プール 0 の王国 20,000 個に Jewelled Egg を入れたもの）: 種類は最も多くて 55（`MAX_KINDS` は 63）で、準備が拒む王国はない。種類の多い札をわざと集めた王国は `TooManyKinds` で拒む。待つ効果の上限は `PENDING_CAP` の 24 に達する王国がある。知っている札の列は `COLUMN_CAP` の 16 枚までである。今の札で山へ戻れる Loot は、Way が戻す Spell Scroll の2枚だけなので足りる。どの財宝も山へ戻す Panic には 30 枚が要る。
- Loot の自己検査（`selfcheck/loots.rs`）: 公開のログと選択と区画の枚数だけから、出た Loot、戻した Loot、残りの枚数を持ち、手ごとに両方のプレイヤーの観測と比べる。Loot の獲得は、廃棄された Jewelled Egg と買われた Looting の数だけであること。使用1回ごとに、コインと Buy、尋ねる回数、Sextant が見る枚数、Sword が届く回数と捨てる枚数、Shield が尋ねられて防ぐこと、Spell Scroll が自分を1回だけ廃棄すること、Insignia が獲得ごとに1回尋ねることを数える。Amphora、Endless Chalice、Figurehead が後のターンの始めに与える分は `OWING` の行が、選んで使う札の数は `plays_picked` が持つ。プール 82（`LOOT_POOL`）は、プール 78 と Jewelled Egg、Looting、Loot と会う札4枚である。このプールの王国だけを `on_trial` で作る。
- 新しい山: `COLUMN_PILES` の行、札ごとの `RUNS` の行、自己検査の `selfcheck/columns.rs` の `COLUMNS` か `SHUFFLED` の行、プールへの先頭の札の名前を足す。
- 自己検査: `selfcheck/columns.rs` が、準備の並びと公開のログだけから列を持ち、手ごとにエンジンの列、差し出す種類、空の山の数、札が与える勝利点トークンと比べる。戻る順は、ログの「使った」の行から自分で持つ列で決め、エンジンが戻したと言う順は使わない。`obscheck` は、サンプリングした局面が使った順を保つことを確かめる。裏向きの札のある山では、めくられた札が、最後の知っている札が離れた時の、まだ見えていない札の1枚であることを確かめる。Knights の攻撃（見せた札、廃棄、残り、相討ち）と、Cultist の攻撃で得る Ruins の枚数、廃棄された Sir Vander の Gold、Dame Natalie が差し出す札、Sir Michael が残す手札は `selfcheck/knights.rs` が、廃棄で引く枚数は `draws_when_trashed` が持つ。Cultist と Knights の使用が与える Action、Buy、コイン、引く枚数は `selfcheck/villages.rs` の `play_gives` が持つ。植えた誤りは `check_mutations.sh` の `column_`、`shuffled_pile_`、`knight_`、`cultist_`、`sir_vander_`、`crumbling_castle_token_` の行である。
- 自己検査のプール 71（`SHUFFLED_POOL`）: プール 65 と Cultist、Dame Anna（Knights の山の名前）。
- 一度に捨てて全部を見せる: Opulent Castle は手札の勝利点の札を先に選び、まとめて捨てる（`Plan::discard_selected_shown`）。1枚ずつの公開の移動をしてから、捨てた時の窓を開く（Q-0421）。
- 大きさと速さ: 列（`Supply::columns`）と使った順（`InPlay::order` と `InPlay::ordered`、22 バイト）の分だけ `State` は大きい。王国の札の種類の一覧は `Kingdom::kinds` に1度だけ作る。`speed play 33 3000 1 5` は 633 億命令、`speed play 0 3000 1 5` は 846 億命令である（`/usr/bin/time -l`）。この3つの山のない対局も、`in_supply` が山の一番上を見る分などを払う。その内訳は切り分けていない。
- 上限（プール 65 と 71 の王国を 20,000 個ずつ、引いたままと、その山を全部入れたもの。テスト `column_bounds_and_the_kingdoms_setup_refuses`）: 準備が拒む王国はない。プール 65 は種類が最も多くて 30（`MAX_KINDS` は 63）、スタックの上限は 277、待つ効果の上限は 14 である。プール 71 は順に 44、275、14 である。山の列は 12 本で、王国の山の 11 本までに Ruins の1本を足した数である。脇で待つ札の上限（`WAITING_CAP`）は Ruins の分だけ増えて 352 になった。

## Debt を指示で受け取る札の単位

Root Cellar、Imperial Envoy、Forum、Craftsman、Gold Mine、Engineer を動かす。自己検査のプール 67（`DEBT_POOL`）は、プール 62 にこの6枚を足す。

- 札の指示で受け取る Debt は `Plan::take_debt`（`Counter::Debt`）の1つで足す。受け取るのはそのターンを操る人で、買った札の Debt と同じである（`turn.rs` の `pay`）。
- Forum の Buy は、この札自身の獲得の能力（`When::Gain`）で、ターンの持ち主が獲得した時だけ足す。
- 自己検査: `DebtRecord` が、購入、返済、指示の3つから各プレイヤーの Debt を持つ。指示の分は公開のログの「使った」の行で数え（Reckless の山は2回、Way を選んだ使用は0回、Gold Mine は受け取る方を選んだ回）、エンジンがまだ積んでいる分を引いて比べる。
- 自己検査の Forum: Buy は `Beside` が、公開のログの獲得から、能力がまだ窓で待っている分を引いて数える。能力が届いた手で数えるので、獲得より後の手でも、手番の開始でも合う。ほかの記録はその Buy を手の前の Buy に足して読み、手番の開始の記録は手番の分を足す。`forum_buys` は、購入、Craftsman の獲得、相手の Forum の能力が届いて札を使わない手で、Buy を確かめる。
- 自己検査の Engineer: `EngineerRecord` が、5以上か Debt か Potion を含むコストの札が獲得の選択肢に出ないことと、自分を廃棄したら2枚目の獲得があることを確かめる。

## Debt と、ターンの残りに働く札の単位

Litter、Change、Snake Witch、Capital City、Galleria、Groundskeeper と、Event の Credit、Asceticism、Practice を動かす。自己検査のプール 74（`REST_OF_TURN_POOL`）は、プール 52 にこの9枚と Gold Mine、Engineer、Highway、Haggler、Supplies を足す。

- 札が払うと選んだコイン（Capital City、Asceticism）は `Plan::pay_coins` で引く。選ぶ決定で Debt を返せるので、選んだ後に返す場所は置かない。
- Change は、Debt を持つかを読む前に `may_act(PayDebtFromCoffers)` を置く。
- Snake Witch は、公開して戻すかを、戻せる時（`can_return`）だけ聞く。札が場を離れると記録が消えるので、相手が Moat で影響を受けないかは、戻す前に読む。
- Asceticism は払う枚数を1コインずつ聞く。行にその数の欄がないので、`encode::check_setup` は Asceticism を拒む。Galleria（獲得のたびに働く効果の列がない）と Groundskeeper（勝利点トークン）も拒む。
- 自己検査（`selfcheck/rest_of_turn.rs`）: Change と Credit の Debt を `DebtRecord` に足し、Groundskeeper のトークンをゲームの終わりの数え直しに足し、Galleria の Buy を購入で比べる。同じ手で届いた Galleria の Buy は、Forum の Buy と同じく、ほかの記録が手の前の Buy に足して読む。

## 見て、取り、値を下げる札の単位

Inventor、Expedition、Mountain Village、Experiment、Quest、Raze、Scouting Party を動かす（Expedition、Quest、Scouting Party は Event）。自己検査のプール 68（`LOOKS_B_POOL`）は、プール 67 にこの7つを足す。

- Inventor は Bridge と同じ `Turn::cheaper` を上げる。行にこの欄がないので、Python の準備は Inventor を Bridge と同じく拒む。
- Clean-up で引く枚数は増減で持つ（`Step::CleanupDraw` は符号付き）。Outpost はターンに1回 2 減らし、Expedition は買うたびに 2 増やすので、どちらが先でも同じになる。
- Mountain Village は `Plan::take_discard`（`Move::DiscardToHand` の見せない形）で捨て札から手札に移す。山札は通らない。相手がその札を知るのは、取った札が捨て札の一番上だった時だけである。Settlers と Bustling Village は見せる形（`discard_to_hand`）を使う。
- 自己検査: `LooksRecord`（`selfcheck/looks.rs`）が、Quest の捨てる枚数と Gold、Scouting Party の Buy と捨てる枚数、Raze が見る枚数（廃棄した時のコスト）を、選択と公開のログから数える。Expedition の次の手札は次の手札の大きさの記録が、Inventor の値下げは `TurnCounts` が持つ。

## ターンをまたぐ効果の単位

Swamp Hag、Lighthouse、Enchantress を動かす。自己検査のプール 70（`LASTING_POOL`）は、プール 67 にこの3枚を足す。仕組みは [kernel-extensions.md](kernel-extensions.md) の「聞き手の1つの形」にある。

- 自己検査の記録 `LastingRecord`（`selfcheck/lasting.rs`）は、何が続いているかを公開のログの使用と答えから、何をしたかを獲得と答えとエンジンの Attack が届いた相手から数え、フェイズの決定のたびに比べる。Hex と Boon の獲得は `Beside` が外した後のログで読む。購入の途中の Cursed Village が Plague を呼ぶことがあるからである。
- Enchantress が指示を置き換えた使用は、ほかの記録から見ると、使ったのに何もしない札である。`replaced`（`selfcheck.rs`）が、手のログの中のその1枚の場所を言い、記録はそれだけを飛ばす。同じターンのほかの使用は、Enchantress のない対局と同じに調べる。
- Enchantress のある対局では、自己検査は `auto_single` を使わない。置き換えの答えを、手として受け取るためである。
