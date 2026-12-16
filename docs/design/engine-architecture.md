# エンジンの設計（M1）

M1 で作るエンジンの型と骨格の設計を記録する。型、関数の形、モジュールの割り当ては `engine/` にあり、中身は `todo!()` である。決定の要点は [ADR 0010](../adr/0010-engine-architecture.md) にある。

ルールブックは `sources/rulebooks/text/` の文字起こしを、その場で読んだ。ページは PDF のページ順（文字起こしの改ページで数えた番号）で書く。ルールは私たちの言葉で書き、文面は写さない。

## 問題

エンジンは決定点ごとに止まり、止まった位置をデータとして状態に持つ（ADR 0004）。探索のために状態を何百万回も複製し、プレイヤーごとに見えるものだけを返し、人間の対局ログを再生する。これから多くの作業者が、数百枚のカードを別々に書く。形を決めにくくしている制約は次のとおり。

- 試作の複製は 299.2 ns で、69.3% がアロケータだった（`docs/research/language-prototype-measurements.md`）。区画ごとにヒープを持っていた。
- 試作では、止まった位置が、その決定で出した手を全部処理するかをコンパイラが確かめなかった。漏れは実行時の panic で、乱数のエージェントは Possession まで届かなかった。
- 探索は、本物の対局の未来（山札の順番、乱数の状態）を読んではいけない。
- 人間のログは山札の順番ではなく、引いたカードの順番を記録する。しかも相手が普通に引いたカードは出ない（[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0003）。
- 複数枚を選ぶ決定の粒度は、AI の行動空間を決める（`docs/brief.md`）。

## 使い方（呼び出し側から見た形）

型より先に書き、型をこれに合わせた。同じコードが `engine/examples/caller.rs` にあり、`cargo check --all-targets` で型を確かめている（G4）。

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
        h.plan().play(self.me.owner, card, Loc::Hand(self.me.owner), Some(self.me), 2);
    }
    /* subject, among, allows */
}

// Militia の犠牲者: 3枚になるまで捨てる。集合として1回だけ受け取る（G3）。
impl Selects for DiscardDown {
    fn set(&self, s: &State) -> SetSpec { SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess } }
    fn take(self, h: Hook<'_>, sel: Selection) -> Spent { h.plan().discard_selected(sel) }
    /* subject */
}
```

## 形

データの形が先にある（foundational-thinking に従う）。

**状態は1つの `Copy` の値である。** `State`（`engine/src/state.rs`）は、全部の区画を固定長の配列か固定容量の列で持つ。複製は `let b = a;` のメモリコピーで、`Vec` や `Box` の欄を足すと derive が通らない（E0204）。大きさは 4,672 バイト、1つのフレームは 13 バイト（`cd engine && cargo test -- --nocapture sizes` の出力、1回。型が同じなら値は変わらない）。

**区画は種類ごとの枚数で持つ。** 手札、捨て札、山札のうち順番の決まっていない部分、Supply、廃棄置き場は `Counts`（種類ごとの枚数、64 バイト）である。山札は「上の既知の列、順番の決まっていない数、下の既知の列」である。捨て札の一番上は公開なので（Dominion2nd の PDF 9 ページ目）、`Own::discard_top` に1枚分を持つ。場のカードは1枚ずつの記録で持つ。

**乱数は状態の外から渡す。** `State::step(choice, &mut dyn Chance)`。エンジンはシャッフルしない。山札の数の部分から1枚取る時に、`Chance` がどれかを決める。順番を誰も見ていない間は、1枚ずつ残りから一様に選ぶのと、先にシャッフルするのとは同じ分布になる。

**止まった位置は、型で答えの決まった構造体である。** カードの止まる場所は `Decide`（決定を待つ）、`Selects`（集合の選択を待つ）、`Then`（先の手順の後に続く）のどれかを実装する。`Decide::Answer` が答えの型を決め、合法手の一覧と、呼び出し側の手の解読は、同じ `among`、`Answer::parse`、`allows` を通る。

**効果は手順の列を書き、エンジンが書いた順に実行する（G1）。** フックは `Hook`（フック開始時の状態を読むだけ）を受け取り、`Hook::plan` で `Plan` に変えて手順を足す。`plan` は `Hook` を消費するので、手順を書いた後に状態を読むコードはコンパイルが通らない（E0382）。フックが返ると、エンジンは手順を逆順にスタックに積み、書いた順に1つずつ、開く窓も含めて最後まで実行する。

1つの手順の流れは3ファイルで追える。`frame.rs`（実行のループ）から `cards/<カード>.rs`（フックと手順）、そして `turn.rs`（手順の実装）である。

型が守る不変条件。

- 状態にヒープがない: `#[derive(Copy)]`。
- 止まった位置が、自分の出した手を全部処理する: 答えの型が止まる場所ごとに決まる。モードの列挙を増やすと `match` が網羅でなくなる（E0004）。
- 登録漏れがない: 登録表、カードの定数、種別から要るフックの確認は、`build.rs` が `data/cards` と `src/cards/` から作る。手で保つ一覧はない。
- カードのコードが区画を直接変えない: `Hook` は `&State` しか渡さない（E0596）。
- 選択の集合を2回使わない: `Selection` は複製できず、消費する関数に1回だけ渡せる（E0382、E0599）。

公開する面は小さい。`Kingdom::start`、`State::{status, decision, legal, step, observe}`、`Observation::{determinize, encode, legal}`、`Chance`、`replay`、`VecEnv`。フレームのスタック、区画の配置、誰が何を見たか、ターンの構造、窓、乱数を使う時点は、どれも外から見えない（`pub(crate)`）。カードを書く人の面（`Behavior`、`Hook`、`Plan`、`Decide`、`Selects`、`Then`、`frames!`）は crate の中だけにある。

行動空間は `Choice::Card(CardId) | Mode(u8) | Stop` で、`Choice::index` は 0 から 791 である（カード番号 783、モード 8、Stop 1）。カード番号は `data/cards/ids.txt` の行で決まり、追記しかできない（F3）。決定の種類 `DecisionKind` は、尋ねたカードの番号と、そのカードの `frames!` の中の位置で、どちらも手で番号を振らない。

## 統合の決定

土台は案 B である。統括の読みと、案を伏せた審査役の点（B 24、A 21）が一致した。理由は次のとおり。

- 状態は `Copy` でヒープがなく、未来（生成器、山札の順番）を持たない。大きさは 2,860 バイト対 6,352 バイトだった。
- 情報の型は、プレイヤーごとの種類の数と「見た」印で、サンプリングは見る側の知識を守る。
- 行動空間は全カード共通のカード番号で、番号の意味が王国によって変わらない。
- 止まる場所ごとに型があり、答えの型が止まる場所で決まる。フックは種別に照らして確かめる。

案 A から移したもの（G）と、土台の直し（F）。

- G1 効果の順番: 実装した。フックは状態を読むだけで、`Plan` に手順を足す。手順は書いた順に、開く窓も含めて最後まで実行する。引く、捨てる、公開する、見る、獲得する、廃棄する、使う、脇に置く、尋ねる、と +アクション などの数の増減も手順である。数も手順にしたのは、後の拡張で数の増減に割り込むもの（-1 コインのトークン、Possession で所有者に回る勝利点トークン）があるからと、全部を手順にすると「書いた順が実行の順」に例外がなくなるからである。引く手順は途中のシャッフルで止まれる（`When::Shuffle` の窓）。持続の効果の登録だけは手順にしない。誰も割り込めず、フックが返るまで誰にも見えないからである。`#![deny(unused_must_use)]` を付けた。
- G2 場に残る理由: 実装した。案 B の `follows`（1つだけ）をやめ、場の記録ごとの `keeps`（その札が残る限り残る札の集合）と、保留効果ごとの `hosts` にした。Throne Room、Royal Carriage、Band of Misfits は `Plan::play` などに自分を渡して、明示的に登録する。スタックからは導かない。Vassal は自分を渡さないので残らない。
- G3 複数枚の選択: 実装した。呼び出し側には、1種類か Stop を1つずつ、非減少の順で出す。ループはエンジンが持ち、カードは `Selects` で集合を頼み、`Selection` を1回だけ受け取る。`Selection` は `Clone` も `Copy` もなく、中身は `card.rs` の外から作れない。消費する関数だけが `Spent` を返し、`take` は `Spent` を返さなければならない。
- G4 呼び出し側の例: 実装した。`engine/examples/caller.rs` に、乱数の対局、複製して進める探索とサンプリング、記録と再生、学習のループの Rust 側がある。
- G5 引きの抜けたログの再生: 実装した（形だけ）。`GameLog::unlogged_draws` と `fallback_seed`、`Script::with_fallback`。ログにない引きは別の乱数で決め、後でログに出たカードは照合する。
- G6 場所による種別: 実装した。`State::types_of(slot, Whose)` で、持ち主の札（`Whose::Player`）と Supply の札（`Whose::Nobody`）を分ける。Band of Misfits は `Whose::Nobody` で調べるので、Inheritance の Estate の山を選べない。
- G7 1つしか手のない決定: 実装した。`Rules::auto_single`（既定で有効）。`Rules` は状態とログに入り、再生は同じ規則を使う。手が1つもない決定は、どちらでも返さない。
- F1 Band of Misfits と Overlord: 実装した。`Me` に `host`（場に残る札）と `this`（「この札」が指すもの）を分けた。Band of Misfits は `Plan::play_supply` で、Supply の一番上の札を Supply に置いたまま使う。「この札」は `This::Supply` で、動かせず、場にない。持続の効果のホストは Band of Misfits になる（Dominion-Rules-DarkAges の PDF 5 ページ目）。Overlord は手元の Empires のルールブックが古い文面（その札に「なる」）なので、`Plan::become_card` と `acts_as` で表す。どちらが現行かは Q-0007 に出した。
- F2 Reckless: 実装した（形だけ）。`EngineFrame::Playing { me, follow }` で、1回の使用の中で指示を2回たどる。Reaction の窓も使用の回数も1回である（DomPlunder の PDF 8 ページ目）。場から捨てる時に山へ戻すのは Clean-up の手順に書いた。
- F3 カード番号の固定: 実装した。`data/cards/ids.txt` に番号を持ち、`tools/cards/validate.py` が確かめる。番号は行の順で連続し、最初の N 行のハッシュを `# frozen` の行で固定する。新しいカードは末尾に足す。消えたカードは `retired` と印を付け、行は消さない。`build.rs` はこの表から `CardId` と `CARD_COUNT` を作る。テストは `tools/cards/test_cards.py` にある（付け替え、途中への挿入、削除を拒むこと）。
- F4 容量: 一部だけ実装した。下の容量の表に、上限ごとの扱いを書いた。保留効果、予約された追加ターン、山札の上の既知の位置、場の記録の全部が手放せない時の4つは、ルールから上限を導けず、準備で拒否もできない。この4つは今も `Inline::push` の panic になる。表現を変えて直す（FOLLOW-UPS）。Boon、Hex、State、ランドスケープは区画の種類を使わない。
- F5 観測の型: 実装した。`Observation` は `State` と別の型で、中の状態は非公開の欄にある。`step` に渡せない。
- F6 フレームに隠れたカードを持たない: 型では強制していない。止まる場所の構造体が `Slot` を持つのを型で禁じると、公開済みの札（Militia で捨てた札など）まで持てなくなる。観測とサンプリングの往復の確認（`observe(determinize(observe(s, p)), p) == observe(s, p)`）で確かめる。Sentry の2枚は「見る」なので山札の上に残し（Dominion2nd の PDF 8 ページ目）、フレームは位置だけを持つ。
- F7 Possession の獲得: 実装した（形だけ）。獲得の手順は `Step::Gain { player, card, to }` で、手順の中で、Possession された人の獲得を、所有者の捨て札に行き先ごと変える（Dominion-Alchemy-Rules の PDF 5 ページ目）。

捨てたもの。案 A の `Hosting` フレームからホストを導く方法（Vassal を残し、Royal Carriage を漏らす）、王国の中の番号の行動空間、山札をシャッフルして順番を持つ方法、`Scripted` のための2本目のシャッフル。案 B の `Window::used` の3枠（溢れると panic）は、64 ビットの集合にした。案 B の Throne Room の `Again` は、エンジンの `Step::Play { times }` にまとめた。

## 受け入れた交換条件

- 状態は 4,672 バイトで、案 B の 2,860 バイトより 1,812 バイト大きい。場に残る理由の集合（48 記録 × 8 バイト）、深いフレームのスタック（96 × 13 バイト）、選択中の印、表向きの脇の群、捨て札の一番上のためである。代わりに、Throne Room の重ね掛けと集合の選択が正しく動き、スタックの上限を準備で確かめられる。複製の時間は測っていない（中身が `todo!()` のため）。
- 同じ種類のカードを区別しない区画を受け入れる。代わりに状態が小さく、山札の順番が引くまで存在せず、ログの再生が1枚ずつの引きでできる。
- 複数枚の選択は決定の数が増える（Militia で2枚捨てるなら2回）。代わりに行動空間が 792 の固定長で、組み合わせごとに道が1本になる。
- 全部の効果が手順なので、フックの中で自分の手順の結果を読めない。読むには続きを登録する。代わりに、書いた順が実行の順になり、後の拡張で割り込みや置き換えの窓を足しても、カードの形が変わらない。
- `State` は生成器を持たないので、呼び出し側が `Chance` を隣に持つ。代わりに、探索が本物の未来を読めず、記録、再生、シードの対局が同じ `step` を通る。
- 4つの容量は、まだ上限での正しい振る舞いがない（F4）。

## 比べた別の形

- カードをデータにして、効果を解釈器で動かす。採らなかった。カードの中身をコンパイラが確かめられず、Possession や Band of Misfits のたびに命令が増える。
- 答えのログから効果を毎回やり直す。カードは読みやすいが、止まるたびにスナップショットが要り、Library のような繰り返しで再実行が二乗になる。
- フックが状態を直接変え、`Flow` を返す形（案 B のまま）。採らなかった。即時の操作と積む操作が混ざり、2行を入れ替えても通って、実行の順が変わった（審査役の確認）。

## 未決の問いと危険

- 区画を種類の数で持つ前提は、全カードで成り立つか。手札や捨て札で同じ種類を1枚ずつ区別するカードが来たら、区画の形を変える（ADR 0010 の見直しの条件）。
- 4つの容量（保留効果、追加ターン、山札の上の既知の位置、場の記録）は、どう直すか。候補は、同じ保留効果を数でまとめること、追加ターンを種類ごとの数で持つこと。
- Clean-up の後の捨て札の一番上（Q-0004）、Reaction の再使用（Q-0005）、Overlord の文面（Q-0007）、コストの比べ方（Q-0008）。
- 1つのフックの手順は8つまでで、カードのテストで確かめる。テストがないカードでは、超えると panic になる。
- `types_of` と `cost_of` に、Inheritance、Trait、コストの減少を全部入れないと、選択の絞り込みと購入がずれる。

## 次に作るもの

`zones.rs`（`Counts`、山札、`mv` と見た印、`census`）と、手順の実行のループを、Village、Militia、Moat で動かし、乱数の対局で `census`、観測とサンプリングの往復、記録からの再生を毎手確かめる。

## M1 が動かす仕組みの通し

grounding の表の行ごとに、どの型で表すかを書く。

- Throne Room と Caravan: `ActionPhase` が Throne Room を選ばせる。`Choose`（`Option<Slot>`）で Caravan を選ぶと `Step::Play { times: 2, by: Throne Room }`。Caravan が場に入り、Throne Room が Caravan の `keeps` に入る。1回目の使用で `at_next_turn` が `PendingEffect { hosts: {Caravan} }` を登録し、2回目でもう1つ登録する。Clean-up で、保留効果のホストの Caravan と、その `keeps` の Throne Room が残る。次のターンの `Window(StartOfTurn)` には Caravan の効果が2つあるが同じ種類なので、決定にならない。
- Outpost: 使うと、`Turn::outpost_played` と `previous_was_mine` を見て、条件を満たせば `ExtraTurn { kind: Outpost }` を予約し、`cleanup_draw = 3`（Seaside2nd の PDF 5 ページ目）。持続の効果を登録して、次のターンまで場に残る。決定はない。
- Possession: `ExtraTurn { kind: Possessed { by } }`。そのターン、`State::actor` が所有者を返し、獲得は手順の中で所有者の捨て札に行き、廃棄は `PossessedTrash` に置かれ、Clean-up の後に戻る。所有者はそのターンずっと相手の札を見る。Potion は `Cost::potion` と `Turn::potions`。
- Ratcatcher と Royal Carriage: 使うと `to_tavern` で酒場マットへ。`TRIGGERS` が `Live::Tavern` で働く。Ratcatcher はターンの始めの窓で、Royal Carriage は `When::ActionResolved` の窓で尋ねる（使ったカードが場に残っている時だけ）。Royal Carriage は `Plan::replay(target, me)` で自分を `keeps` に入れる。
- Inheritance: 購入の答え `BuyAnswer::Event`。Supply の勝利点でない Action（4 コイン以下）を選び、長く脇に置く記録にして、`Tokens::inherited` に種類を入れる。`types_of(Estate, Whose::Player(p))` がその種別を返し、使うとその札の指示をたどる（Dominion-Adventures-Rules の PDF 17 ページ目）。
- Druid: 準備で Boon の山から3つを `FateDecks::druid` に表向きに置く。Boon は区画の種類を使わない。選ぶ決定の答えは Boon の番号で、`Choice::Card` に Boon のカード番号を出す。
- Werewolf: `PLAY` が `Turn::phase` を読む。Night なら `attack_others` の後、`hex_each` で Hex を1枚だけめくり、守られていない各プレイヤーがそれに従う（Dominion-Nocturne-Rules の PDF 3 ページ目）。State は `Tokens::states` のビット。Attack なので Moat の窓が開く。
- Pooka と Cursed Gold: 準備で初期の Copper を1枚 Cursed Gold に置き換える。Cursed Gold は `Autoplay::Unsafe` で、まとめて出すモードでは出ない。
- Way of the Mouse: 準備で Mouse の札を長く脇に置く記録にする。`ChooseWay` で Mouse を選ぶと、その札の `PLAY` を `This::Aside` でたどる。脇の札は動けない（Dominion-Menagerie-Rules の PDF 14 ページ目）。
- Trait（Cheap、Reckless）: 準備で `Landscapes::traits` に山を記録。Cheap は `cost_of` で 1 下げる。Reckless は `Playing { follow: 2 }` と Clean-up での山への返却。
- Band of Misfits と Overlord: F1 のとおり。Debt は `Cost::debt` と `Tokens::debt`。返済は購入の答え `BuyAnswer::PayDebt`。
- Tomb: ランドスケープの `TRIGGERS`（`When::Trash`、`Live::Table`）。必須で1種類なので決定にならない。
- Moat、Militia、Bureaucrat、Bandit、Witch: Attack を使うと、効果の前に各相手の `Window(AttackPlayed)` を開く。Moat は `unaffected` で印を付け、`EachOther` が飛ばす。Militia は集合の選択、Bureaucrat は山札の上への公開の移動、Bandit は上の2枚を表向きの脇の群に置いて選ばせ、Witch は Curse の獲得。
- Sentry、Library、Harbinger、Vassal、Artisan: Sentry は上の2枚を「見る」（山札の上の既知の位置、本人だけが見る）。Library は1枚ずつ引き、Action を表向きの脇の群へ。Harbinger は捨て札から山札の上へ（捨て札の一番上が変わりうる、Q-0004）。Vassal は山札の上を捨て、Action なら `Plan::play(.., by: None, 1)`。Artisan は手札への獲得と、手札から山札の上への移動（本人だけが見る）。

## 審査の9つの負荷ケース

1. Throne Room が Throne Room を使い、それが Caravan と Village を使う: TR2 は Caravan と Village の `keeps` に、TR1 は TR2 の `keeps` に入る。Caravan は保留効果のホストなので残り、TR2 と TR1 も残る。Village は残らない。保留効果は2つで、ホストはどちらも Caravan。
2. Possession のターンに Militia、所有者の Moat、Band of Misfits、獲得: 決定は所有者が答える。Militia の窓は所有者のもので、所有者が自分の Moat を出す（Dominion-Alchemy-Rules の PDF 5 ページ目）。Band of Misfits は `Whose::Nobody` で Supply を見る。獲得は所有者の捨て札へ行き先ごと変わる（F7）。
3. Sentry で1枚廃棄、1枚戻した後、5枚引く途中でシャッフル: 戻した札は本人だけが知る既知の位置。引く手順は1枚ずつ取り、山札が空になった所でシャッフルの窓を通り、捨て札が数の部分に入る。捨て札の見た印は消える。相手は廃棄された札だけを知る。
4. Library で Action を脇に置きながら山札が尽きる: 脇の札は表向きの群（数）にあり、シャッフルに入らない（Dominion2nd の PDF 13 ページ目）。引く手順が途中でシャッフルする。
5. ターンの始めに Caravan、酒場の Ratcatcher、Reckless か Cheap の山: 窓の候補は Caravan と Ratcatcher の2種類で、本人が順を選ぶ。必須の Caravan が残る間は Stop を出さない。Reckless と Cheap はターンの始めの効果ではない。
6. Night の Werewolf と、山札を公開させる Hex、State を与える Hex: Hex は1枚だけめくり、各相手が従う（`hex_each`）。公開は全員に見える移動で、State は `Tokens::states`。
7. Inheritance の Estate を Throne Room で使う、Band of Misfits の対象に Estate: Throne Room の `allows` は `Whose::Player` で Estate を Action と見る。使うと受け継いだ札の指示をたどる。Band of Misfits は `Whose::Nobody` なので Estate の山を選べない（G6）。
8. 後のマイルストーン: Knights の山は `PileOrder::Shuffled`。山札の途中の既知の位置は表せない（ADR 0010 の見直しの条件）。64 を超える種類は準備で拒否。コストの減少は `cost_of` の1か所。獲得への複数のプレイヤーの反応は、手番の人から順に窓を開く。
9. AI の側: サンプリングは観測を1回コピーし、相手の見えない位置に `unknown` の数から配る。状態に未来がないので、ノードごとに新しい `Chance` で進められる。費用は測っていない。行動空間はカード番号なので、王国が変わっても同じ出力が同じカードを指す。

## 容量の表（F4）

| 容量 | 値 | 扱い |
|---|---:|---|
| 区画に入る種類 `MAX_KINDS` | 64 | 準備で拒否（`TooManyKinds`）。Boon、Hex、State、ランドスケープは数えない。 |
| 1種類の枚数 | 255 | ルールから。2人戦で最も多い Copper でも 60 枚。 |
| ランドスケープ | 6 | 準備で拒否。 |
| Supply の山 | 24 | 準備で拒否。 |
| 1つの決定の手 `Legal::MAX` | 128 | ルールから。64 種類 + ランドスケープ 6 + モード 8 + Stop = 79。 |
| フレームの積み `STACK_CAP` | 96 | 準備で拒否。`Kingdom::stack_bound` が、基本の数に、別の札を使えるカード（`PLAYS_CARDS`）の枚数の2倍を足して計算する。入れ子の使用は1段ごとに別の札が要るからである。 |
| 窓の使用済み | 64 ビット | 溢れない。 |
| 1つのフレーム | 16 バイト | コンパイル時の確認（実測 13 バイト）。 |
| 1つのフックの手順 `PLAN_CAP` | 8 | カードのコードで決まる。カードのテストで確かめる。M1 の最大は Sentry の 4。 |
| 長く脇に置く記録 | 4 | ルールから。M1 では Mouse の札 1 と Inheritance（1人1回）2 の計 3。 |
| 表向きの脇の群 | 数で持つ | 溢れない。1人に同時に開く群は1つという仮定（M1 の Library と Bandit）。 |
| 山札の下の既知の位置 | 4 | ルールから。M1 には山札の下に置く札がない。 |
| 場の記録 `IN_PLAY_CAP` | 48 | 上限では、もう区別の要らない記録を数に落とす（使用中でない、`keeps` が空、誰の `keeps` にもない、保留効果のホストでない、`acts_as` がない）。落とせる記録が1つもない時は未解決。 |
| 保留効果 `PENDING_CAP` | 24 | 未解決。Duration を1ターンに何度でも使えるので、ルールから上限が出ない。 |
| 予約された追加ターン | 4 | 未解決。Possession は重ねて使える（Dominion-Alchemy-Rules の PDF 6 ページ目）。 |
| 山札の上の既知の位置 `TOP_CAP` | 16 | 未解決。引かずに山札の上に何枚も置く連鎖を、ルールからは止められない。 |

種類の上限を上げる費用。`Counts` は1種類につき1バイトで、状態には 22 個ある（プレイヤーごとに 9 個、Supply、廃棄置き場、場の数の部分 2 個）。上限を 64 から 128 にすると、`Counts` で 1,408 バイト、`KindTable` で 192 バイト、計 1,600 バイトほど増える（計算、測っていない）。全拡張の王国で区画に入る種類の最大は、分割の山（Knights 10 種、Castles 8 種）や付属の非 Supply の札を重ねると 64 を超えうるが、数えていない。Black Market の山を区画に入れると種類が数十増えるので、その山は別の列として持ち、買った札だけが種類を使う形にする必要がある。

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

まとめると、30 項目のうち、ルールブックで確かめたものが 27 ある。そのうち 8 項目（1、3、9、10、13、17、21、22）は案の仮定と食い違い、設計を変えた。一部だけ確かめ、残りが見つからないものが 2（5、23）、見つからないものが 1（26）である。見つからない部分は [docs/rules/open-questions.md](../rules/open-questions.md) の Q-0005、Q-0007、Q-0008 にした。

カードの単位で決める細部（ここでは決めない）: Way of the Mouse が脇の Duration を使った時に、Way に使った札が残るか。Harbinger で捨て札の途中から取った後の一番上（Q-0004）。Bandit で公開した2枚の扱い。Library で脇に置かない選択。Vassal で使う札がシャッフルで動いた場合。Pooka の廃棄の選択。Cursed Gold 以外の財宝の自動の可否。

## 財宝をまとめて出すモード

2026-12-16 のユーザーの決定である（Q-0006）。財宝の段の答え `TreasureAnswer` に `PlayAll` を足した。手札の財宝のうち `Autoplay::Safe` のものを `Slot` の順に出し、`Autoplay::Unsafe` のものは手札に残す。財宝のカードは `AUTOPLAY` を書かないとコンパイルが通らない（`build.rs` が種別から確認を作る）。dominion.games の自動の財宝出しが何を除くかは、ユーザーの記憶（Cursed Gold、Fool's Gold、Goat、持続の財宝など）で、確かめていない。エンジンの印は、カードの効果から各カードの作業で決める。

## 後のマイルストーンの仕組み

- 山とプレイヤーのトークン: `Pile::tokens` と `Tokens`。核の変更なし。
- 交換する Traveller: 場から捨てる時の窓と、交換の手順。核の変更なし。
- Project: 買えるランドスケープ。持ち主は `Tokens` のビット。核の変更なし。
- Artifact: `Landscapes` に持ち主。核の変更なし。
- Villager と Coffers: `Tokens` の数。使うのはアクションと財宝の段のモード。核の変更なし。
- Exile: `Loc::Exile` と `Counts` をプレイヤーごとに。列挙の値を足す。
- Horse: 非 Supply の山。核の変更なし。
- Loot: `PileOrder::Shuffled` の非 Supply の山。核の変更なし。
- 分割の山と回る山: `PileOrder::Runs`。核の変更なし。
- 違う札の混ざった山（Knights、Ruins、Castles）: 山ごとの数の部分を `Supply` に足す。
- Shelter: 準備の初期の山札。核の変更なし。
- Ally と Favor: ランドスケープと `Tokens` の数。核の変更なし。
- Shadow: シャッフルで山札の下に置く。山札の下の既知の位置の上限を見直す。
- Omen と Prophecy: `Landscapes` の Sun のトークン。核の変更なし。
- コストの減少: `cost_of` の1か所と `Turn` の数。核の変更なし。
- 獲得、購入、廃棄、捨て、公開の時の効果: `When` の値と、その手順の窓。カードの形は変わらない（G1）。
- 同時の効果の順をプレイヤーが選ぶ: `Window`。M1 にある。
- 獲得の置き換え: 獲得の手順の窓（Possession の上書きと同じ場所）。核の変更なし。
- 動いた後の札を効果が探す: `PlayRef` の世代。数の区画で「今獲得した札」を探すには区画ごとの出口の数を足す。
- 何種類もの追加ターン: `TurnKind` の値。核の変更なし。

核の型を変えるもの: 手札や捨て札で同じ種類を区別するカード、山札の途中の既知の位置（Stash）、64 を超える種類。どれも ADR 0010 の見直しの条件である。

## サイズの測り方

`cd engine && cargo test -- --nocapture sizes` を1回実行した出力。型が同じなら値は変わらない。

| 型 | バイト |
|---|---:|
| `State` | 4,672 |
| `Frame`（最大のフレーム） | 13 |
| `Zones` | 2,547 |
| `Own` | 620 |
| `InPlay` | 945 |
| `PendingEffect` | 24 |
| `Observation` | 4,744 |

複製の時間は測っていない。中身が `todo!()` で、動く `State` を作れないためである。
