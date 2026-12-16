# 形式的な検証: 追加ターンのあるターンの並び（M1）

エンジンが追加ターン（Outpost のターンと Possession のターン）を含むターンの並びを、文書の決まりどおりに進めるかを、3つの確かめで調べた。1つ目は、決めた範囲の遊び方の順を全部たどる探索で、各状態を手で置いてから動かす（下の「手で置いたもの」と「鍵」）。2つ目は、誰も手で置かない自然な対局の照合で、同じ文書の決まり（`Spec`）とターンの境目ごとに比べる（下の「自然な対局との照合」）。3つ目は、待つ追加ターンの列の関数を、たどり着けない列も含めて Kani で証明するもの（下の「Kani による列の証明」）。どれも1つでは足りず、互いの穴を埋める。検証は本物のエンジンの状態を動かして行い、手で作った型はエンジンの横に置かない。コードは `engine/src/verify_turns.rs`、`engine/src/verify_natural.rs`、`engine/src/turn.rs` の末尾の `#[cfg(kani)] mod proofs`、次に変える作業者が読む手順は `.claude/skills/verify-turn-sequence/SKILL.md` にある。ルールの出典は [docs/rules/turn-structure.md](../rules/turn-structure.md) の手順 1、10、11 と A1、[docs/rules/cards/seaside.md](../rules/cards/seaside.md)、[docs/rules/cards/alchemy.md](../rules/cards/alchemy.md)、[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0011、Q-0016、Q-0017、Q-0018 である。数はどれも、書き添えたコマンドの1回の実行の出力である。

## 道具と、それが答えること

問いは「どの順でカードを使っても、エンジンは規則が許すターンを取るか」である。状態は小さく、順は多い。この単位を始めた時、この機械にはモデル検査の道具（TLC、Apalache、Kani）がなかった。問いはコードそのものについてで、状態も小さいので、本物のエンジンの状態を全部たどる明示的な状態探索を選んだ。2026-12-17 に、ユーザーの許しを得て Kani 0.68.0 と TLC が入った（`.orchestrate/tools/README.md`、リポジトリの外）。探索を選んだ理由は今も変わらない。Kani は、列の関数を、たどり着けない列も含めて全部の入力で確かめる部分に使った（下の「Kani による列の証明」）。

- 1つの節点は、あるターンが最初に返した決定で止まった本物の `State` である。
- 1つの遷移は、その節点から1ターンを本物のカードの使用で進め、`State::step` を、後のターンが決定を返すかゲームが終わるまで呼ぶ。
- 状態は鍵（下の「鍵」）で合わせ、新しい鍵が出なくなるまでたどる。深さの上限はない。たどり着く鍵の集まりが閉じるので、範囲の中のどれだけ長い遊び方にも性質が成り立つと言える。ただしそれは、確かめるコードが、鍵と、証人が変える部分の外を読まない時に限る（下の「鍵」の「通った時に言えること」）。
- 各遷移で8つの性質を確かめる。比べる相手は、文書から書いた次のターンの決まり（`Spec`）と、性質の文そのものである。`Spec` は `ExtraTurns` を写したものではない。手札の枚数、場に残る札、同点の決まり、操られたターンで答える人も `Spec` に書き、探索と自然な対局の照合が同じものを使う。読みを変える時は1か所を変える。

答えないこと: 範囲の外のカード、3人以上、1ターンの中での使う順、手で置いた状態（下の「手で置いたもの」）の外で起きること。鍵が足りることは、各鍵に残した証人の状態で確かめた（下）。証人にならなかった状態については、その確かめを通した推論である。手で置いた部分が効く変更は、探索では見えない。それを自然な対局の照合が補う。

## 範囲

作ったとおりに書く。

- 2人戦。王国は Outpost、Possession、Caravan、Throne Room、Village と、Possession が要る Potion の山。Village は手札の印にだけ使い、使わない。
- どの種類のターンでも（Possession のターンでは操る人が）、次の 64 通りの組から1つを、この順で使う: Outpost を 0 回、1 回、2 回、または Throne Room で1枚。Possession を同じく。Caravan を 0 回、1 回、Throne Room で1枚、または Throne Room で Throne Room を使い、内側の Throne Room が2枚の Caravan を2回ずつ使う。
- どのターンも、Province の山を空にして終わってよい（終わりの条件を本当に満たす）。
- `Rules::auto_single` は切った時と入れた時の両方。入れた時は、遷移ごとに、次の手札に Village を入れるか入れないかも選ぶ。入れないと、次のターンは選べる手が全部1つになり、決定を1つも返さない（A1 の場合）。
- 範囲の外: 3人以上、ほかのカード（準備が拒むか、この王国にない）、1ターンの中で使う順（組ごとに上の順だけ）、購入と獲得、財宝、3つの山が空になる終わり。

### 手で置いたもの

遊び方を選ぶために、ゲームの手でない書き換えをしている。どれも、追加ターンの列、ターンのプレイヤーと種類、保留効果、場の札には触れない。`Turn` で書き換えるのは、各遷移の初めには Action の数だけ、最初の節点を作る時には `Turn::phase`（Action のフェイズにする）だけである。最初の節点では、スタックのいちばん上の枠も、P0 の Action のフェイズの枠に置き換える。

- 最初の節点の前に一度: 各プレイヤーの Copper を廃棄置き場に移し、Estate 3枚、Duchy 3枚、Province 3枚、Curse 5枚を同じように配る（得点は両方 28 点で変わらず、どの終わりも同点の決まりで決まる）。Curse の山はこれで空になり、Copper の山は廃棄置き場に移して空にする（手に Action も財宝もなければ、全部の選択が強制になり、何も買わない）。P0 の手札に Village を入れ、ターン1を Action の決定に戻す。
- 各遷移の初めに: ターンのプレイヤーの手札を、使う組に要る札だけにする（Supply から取る）。Action を 20 にする。どちらのプレイヤーも、場の外の Action と財宝を廃棄置き場に移し、残り（Action でも財宝でもない札）を山札に混ぜる。次の手札に Village を入れる時は、Caravan が先に引く枚数の下に Village を置き、相手の手札にも1枚入れる。最後に Supply の枚数を最初の値に戻す（`Zones::set_supply`、テストだけの書き込み。`engine/src/zones.rs`）。
- 終わりの遷移では、使う前に Province の山を Supply から外す。
- 引く札は `Draws`（この検証の偶然の源）が、山札に Action でも財宝でもない札がある限りそれを選ぶ。どの遷移も同じ種から始める。

エンジンに足したテストだけの書き込みは `Zones::set_supply` の1つである。レビュー A の型も同じ書き込みを1つ足していた。

## 性質

各性質を1文で、壊れた時の害と、それを保つコードとともに書く。「確かめた数」は下の「数」の節にある。

1. 追加ターンを1つも落とさず、列は文書が待たせるターンだけをちょうど持つ。害: 規則が与える追加ターンを失うか、与えないターンを得る。コード: `turn.rs` の `ExtraTurns`、`ExtraTurns::end_turn`、`ExtraTurns::take`、`ThisTurn`、`run_step` の `Step::ExtraTurn`、`cards/alchemy/possession.rs` の `play`。確かめ方: 各遷移で `ExtraTurns::dropped` が 0 で、列の中身が文書の待つターンと等しい。列がいちばん長くなった時の長さも測る（`Measure::queue`）。探索が示すのは、落ちるターンがないことと、範囲の中で列がいちばん長くて 3 であることである。容量が 3 でもこの確かめは通るので、容量 4 そのものは確かめていない。容量 4 を超えないことと、入りきらないターンを `dropped` がちょうど数えることは、Kani の証明が示す（下）。
2. Possession のターンはそのプレイヤーの2回続けての追加ターンにならず、Outpost のターンはそのプレイヤーの3回続けてのターンにならない（Q-0017 の選択肢 A、ターンが行われる順で数える）。害: エラッタが許さないターンを得る。コード: `ExtraTurns::take`、`previous_was_mine`、`start_turn`。確かめ方: 実際に行われたターンの並びで、各ターンを直前の2つと比べる。
3. 次のターンは文書の決まりが名指すものである。直前のターンのプレイヤーの待つターンが先、次に相手の待つターン、なければ通常の順。1人に複数待つ時はその人がどの順を選んでもよいとして、次のターンについては選べる順を全部比べる。その先は、エンジンが残した列だけをたどる（選ばなかった順の残りはたどらない）。害: 違うプレイヤーが動く。コード: `ExtraTurns::take`、`start_turn`（通常のターンのプレイヤーを `Tokens::normal_turns` で選ぶ）、`end_turn`、`possession.rs` の `play`。選ぶ順がその後のターンも変えないことは、この探索では示していない。PR 22 のレビューが、文書の決まりだけの型で確かめた（レビューの作業木にある未追跡の道具 `scratch/tools/orders.py` の出力、`abstract states=45 transitions=180 next_turn_depends_on_order=0 remainder_depends_on_order=8 later_turns_depend_on_order=0`）。選ぶ順で残りの列が変わる場合は 8 あるが、その後に行うターンはどの順でも同じだった。
4. Outpost を使ったターンの次の手札は3枚で、Possession のターンの決定は全部、操る人が答える。害: 手札の枚数が違う。操られた人が自分のターンを決める。コード: `cards/seaside/outpost.rs` の `play`、`cleanup_discard`、`Step::CleanupDraw`、`start_turn` の `Turn::controller`、`frame.rs` の `State::actor`。獲得が操る人に行くことは、範囲のカードが獲得しないので確かめていない。
5. 各 Clean-up の後、ターンのプレイヤーの場には文書が残すと言う札だけがある。Outpost はそのターンが次に来る時だけ、Caravan は全部、Throne Room は残る Duration を直接使ったものだけ（Throne Room で使った Throne Room は残らない）。害: 札が山札の巡りから外れる、または早く戻る。コード: `zones.rs` の `Zones::staying` と Clean-up の移動、`outpost.rs` の `play`、`cards/seaside/caravan.rs` の `play`、`cards/dominion/throne_room.rs` の `Choose::resume`、`run_step` の `Step::Play`（`keeps`）、`start_turn`、`end_turn`。
6. どの `step` も決定かゲームの終わりを返し、その間に始めるターンは 2 以下である（A1）。害: 呼び出し側が止まる、またはターンの決定を見落とす。コード: `frame.rs` の `State::step` と `State::run_with`、`start_turn` の `Turn::return_first`。確かめ方: 各 `step` の後、止まった位置か結果があり、ターンの番号の増えが 2 以下である。返らない `step` は、`Draws` が1遷移で 1,000 枚を引いた所で止め、P6 の違反に数える。
7. ゲームは終わりの条件が成り立ったターンの終わりに終わり、待つターンがあっても、その後にターンは始まらない。害: 終わった後の追加ターンが結果を変える。コード: `end_turn`、`State::run_with`。確かめ方: 終わりの遷移で結果があり、ターンの番号が増えず、決定がなく、次の手札は引いてある。
8. 同点の決まりは通常のターンだけを数える。害: 同点で違うプレイヤーが勝つ。コード: `score`、`start_turn`。確かめ方: 両方 28 点なので、勝者は `Spec` が数えた通常のターンの数で決まる（P0 が1つ多ければ P1、同じなら分け合う）。

範囲の中で、ターンの終わりのうち1人に違う追加ターンが2つ以上待っていたものは、下の数の `several_waiting` である。そのどれでも、選ぶ順で次のターンが変わったことはない（`choice_dependent=0`）。

## 鍵

節点を合わせる鍵は、`State` の次の5つである。

| 成分 | 読むコード |
|---|---|
| `ExtraTurns::queue`（並びのまま） | `ExtraTurns::take` |
| `Turn::player` | `ExtraTurns::take`、`start_turn` |
| `Turn::kind` | `ExtraTurns::take`（Possession の制限） |
| `Turn::previous_was_mine` | `ExtraTurns::take`（Outpost の制限）、`outpost.rs` の `play`（場に残るか） |
| `Tokens::normal_turns` で P0 が先か | `start_turn`（通常のターンのプレイヤー）、`score`（同点） |

鍵が足りることの確かめ（検証の中で毎回行う）:

- 各鍵は、違う道で着いた状態を証人として最大 64 個まで残す。新しい証人は、鍵が外した部分（各プレイヤーの場の Outpost、Caravan、Throne Room、Possession、手札の枚数、山札の枚数、待つ Caravan の引きと Outpost の保留、節点の決定の種類）の組が、残した証人のどれとも違う時だけ取る。
- どの証人からも全部の遷移を動かし、最初の証人と比べる。比べるのは、次のターン、次の鍵、文書の状態（`Spec`）、各性質の判定、終わりなら勝者、パニックしたか。どれかが違えば `key_mismatches` に数える。証人を取る時にも、文書の状態が最初の証人と同じかを比べる。

外した部分を鍵に入れない理由: 場に残る札と保留効果は、持ち主がもう一度ターンを行えば、その Clean-up で全部入れ替わり、どのターンを取るかを読まない。手札は各遷移の初めに手で置き直す。山札は Action でも財宝でもない札だけで、どの札が来ても並びは変わらない。この推論を、上の比べで確かめた（どれも `key_mismatches=0`）。

成分を1つずつ鍵から外す植え（`the_check_catches_each_component_left_out_of_the_key`）では、どの成分でも確かめが落ちた（数は下）。`Turn::kind` だけは、落ちたのが文書の状態の比べ（同じ鍵の2つの状態が違うターンの歴史を表す）だけで、エンジンの次のターン、次の鍵、判定、勝者の違いは出なかった。この範囲では、通常のターンは列が空の時にだけ始まり、Outpost のターンは同じプレイヤーのターンの後に、Possession のターンは相手のターンの後にだけ来るので、ほかの成分から種類が決まる、と読める（推論。確かめたのは、違いが出なかったことだけである）。それでも鍵に残した。`ExtraTurns::take` が `prev.kind` を読み、文書の決まりも読むので、外すと、合わせた2つの歴史のうち片方についてしか文書の決まりを確かめない。ほかのカードを足せば、この種類は分かれうる。

### 通った時に言えること

探索が通った時に言えるのは、範囲の中のどれだけ長い遊び方でも、確かめたコードが鍵と証人の変える部分の外を読まない限り、8つの性質が成り立つことである。手で置くこと（上の「手で置いたもの」）で、次の部分は1度も変えていない。

- ターンの番号（`Turn::number`）。手で置き直さないが、証人をこれで選ばないので、違う番号の証人があるとは限らない。今のエンジンは `prev.number > 0` としてだけ読む。
- 捨て札の山。各遷移の初めに空にする。
- 対局で配られたままの山札と手札。山札は Action でも財宝でもない札だけにして混ぜ直し、手札は使う組の札だけにする。山札が足りずに混ぜ直す引きは起きない。
- Supply。各遷移の初めに最初の枚数に戻す。
- 通常のターンの数以外のトークン。
- Possession のターンで脇に置いた札（`Loc::PossessedTrash`）。鍵にも、証人を選ぶ組にも入れていない。

このどれかを読む変更は、探索では性質を破っても通りうる。PR 22 のレビューは、3つの変更でそれを示した（Possession のターンをターン 12 の後は行わない、捨て札が 20 枚以上なら Outpost のターンを行わない、Outpost の3枚を混ぜ直さずに引く）。3つとも探索の2つのテストを通り、レビューの自然な対局の照合だけが落とした。この単位で、同じ照合を同じ `Spec` でリポジトリに入れた（下の「自然な対局との照合」）。

そういう変更をする時の決め方は、スキルの「Does my change touch it?」に書いた。手で置かない部分（新しいトークン、`Turn` や `ExtraTurns` の新しい欄、脇に置いた札）なら、`Key` と `COMPONENTS`（外す植えも足す）か `shade` に入れて、探索で確かめる。手で置く部分（手札、山札、捨て札、Action、Supply）とターンの番号なら、探索では変えられないので、自然な対局の照合の全部の実行に頼り、その出力で対局がその場合に届いたことを見る。届かなければ、`selfcheck::kit::Game` で場合を組む単体テストを足す。

## 自然な対局との照合

`engine/src/verify_natural.rs`（`verify_turns` の子のモジュール `natural`、テストだけ）は、手で置かない対局でエンジンを同じ `Spec` と比べる。

- 対局: 自己検査（`selfcheck`）の 29 種の王国のカードから 10 種を選ぶ。対局の番号を 4 で割った余りで、Outpost と Possession の両方、Outpost だけ、Possession だけを入れ、余りが 3 の時はどちらも入れない。残りは等しい確からしさで選ぶ。手は自己検査の `Uniform` と `Greedy` が選び、`auto_single` は対局ごとに入れる時と切る時を交互にする。1,000 ターンを超えた対局は打ち切って `capped` に数える。
- ターンの境目ごとに比べること: 次のターンと待つターン（`Spec::next`。1回の `step` が2ターン始めたら、間のターンも開く）、終わったターンのプレイヤーの手札（`Spec::hand` の 3 枚か 5 枚に、もう引いた Caravan の枚数を足す。少なくてよいのは、山札が空で、捨て札が、Possession のターンで脇に置かれて Clean-up の後に戻った札の数以下の時だけ）、場に残る札（`Spec::in_play_after`。ほかの札が残っていないことも見る）、ゲームの終わり（条件を満たしたターンで終わり、その前の境目では満たしていない）、同点の決まり（`Spec::winner`）、各決定に答える人（`Spec::actor`）。1回の `step` が始めたターンが 3 以上でも落とす。
- 1ターンに何を使ったかは、決定の流れから数える（行動フェイズで使う札、Throne Room が選ぶ札、Vassal が使う札）。Throne Room で Throne Room を使い、`auto_single` を入れた時は、強制された選択が返らないので、どの Throne Room が何を使ったか分からない。その境目では Throne Room の枚数を比べない（`thrones_unseen`）。
- 数え: 対局、境目、Outpost のターン、Possession のターン、行われずに消えたターン（`lapsed`）、終わり、ターンが待ったままの終わり、同点、手札、足りなかった手札、場、決定、Possession のターンの決定。違いは種類ごとに数と最初の例を出す。テストは、違いが1つでもあるか、`games`、`boundaries`、`outpost_turns`、`possessed_turns`、`lapsed`、`ends_with_turns_waiting`、`ties`、`possessed_decisions` のどれかが 0 なら落ちる（全部の実行では `short_hands` も）。

大きさは2つ。ふつうの `cargo test`（CI も）が動かす `the_turn_sequence_holds_in_natural_games` は、手ごとに 40 局である。スキルのコマンドが動かす `the_turn_sequence_holds_in_many_natural_games`（`#[ignore]`）は、手ごとに 20,000 局である。数は下の「数」の節にある。

届かないこと: 決定を1つも返さないターン（全部の実行で `jumps=0`）と、3つ待つ列（列の容量を 2 にする植えが 20,000 局の照合を通った。下の「植えた誤り」）は、自然な対局では起きなかった（PR 22 のレビューの照合でも、Uniform の 50,000 局で `jumps=3` だった）。そこは探索が受け持つ。逆に探索は、上の「通った時に言えること」の部分を変えない。どちらも完全ではなく、互いの穴を埋める。対局が出会わない遊び方（たとえば、ある順の使い方）は、どちらでも確かめていないことがある。

## Kani による列の証明

`engine/src/turn.rs` の末尾の `#[cfg(kani)] mod proofs` に、2つの証明がある。Kani 0.68.0（CBMC 6.11.0）で `cd engine && cargo kani` と動かす。入力は、4 項目までのどの列（項目は Outpost のターンか Possession のターン、どちらのプレイヤーのものでも）、そのターンに得たどの組、`take` が読む前のターンの欄（プレイヤー、種類、番号、前のターンが同じプレイヤーか）のどの値でもよい。たどり着けるかは問わない。ループの展開は 6 回までで、展開が足りたことも Kani が確かめる（`unwinding assertion` が全部 SUCCESS）。

- `end_turn_keeps_every_turn_earned_or_counts_it_dropped`: `ExtraTurns::end_turn` は panic せず、列は 4 を超えない。待っていたターンはそのままの順で残り、得たターンは Outpost のターンを先に、空きがある間だけ後ろに入る。`dropped` は、入りきらなかった数だけちょうど増える。そのターンに得たものは空に戻る。`dropped` は 255 で止まるので、254 未満から始める。
- `take_hands_out_only_what_the_limits_allow`: `ExtraTurns::take` は panic せず、通常のターンも、2023 年の2つの制限が許さないターンも、待っていなかったターンも出さない。前のターンのプレイヤーの待つターンを全部見てから、相手のものに移る（Q-0011 の今の読み）。列から出たものは、種類ごとに、出したターンと、行わなかったと数えたターンの和にちょうど等しい。行わなかったターンは、制限が許さないものだけである。残りの列は順を保つ。何も出さない時は列が空である。

数は下の「数」の節にある。Kani が言えないこと: どのターンを文書が待たせるか、カードの使用、Clean-up、A1、ゲームの終わり。これらは探索と照合が受け持つ。CI の機械には Kani がないので、CI は動かさない。

## 見つけたこと

範囲の中で、今のコードはどの性質も破らない。下の実行で、探索の8つの性質の違反は全部 0、鍵の食い違いも 0、自然な対局の照合の違いも 0 で、Kani の2つの証明はどちらも通った。

## 数

HEAD 7022ef0 で、`cargo clean` の後、`cd engine && cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture` を1回動かした（ビルドは別に済ませた）。6つのテストが通り（`test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 386 filtered out; finished in 29.64s`）、`/usr/bin/time -p` は `real 30.02` を出した。前後の load average は 9.51 と 10.20 だった（`sysctl -n vm.loadavg`、16 コアの Apple M4 Max を他の作業と分け合う）。時間は参考の値である。探索の数は、bf4ee1d の時と同じだった。

続けて `cd engine && cargo kani` を1回動かした。`Complete - 2 successfully verified harnesses, 0 failures, 2 total.` を出し、`take_hands_out_only_what_the_limits_allow` は `** 0 of 560 failed (4 unreachable)` と `Verification Time: 41.509075s`、`end_turn_keeps_every_turn_earned_or_counts_it_dropped` は `** 0 of 286 failed (1 unreachable)` と `Verification Time: 9.007509s`、`/usr/bin/time -p` は Kani のビルドを含めて `real 57.64` を出した。届かない確かめ（unreachable）は、Kani の出力では書式の組み立てや揃えの確かめなど、標準ライブラリの中のもので、証明の assert ではない。

自然な対局の照合の全部の実行（手ごとに 20,000 局）の出力:

- `natural full agent=Uniform: games=20000 capped=0 boundaries=2402584 jumps=0 outpost_turns=11258 possessed_turns=49 lapsed=78 ends=20000 ends_with_turns_waiting=150 ties=1713 wrong=0 seconds=16.4`
- `natural full agent=Greedy: games=20000 capped=0 boundaries=1512580 jumps=0 outpost_turns=55606 possessed_turns=11234 lapsed=3013 ends=20000 ends_with_turns_waiting=813 ties=487 wrong=0 seconds=13.2`
- `natural full both agents: hands=3915164 short_hands=158 in_play=3875164 thrones_unseen=1242 decisions=18145995 possessed_decisions=53455`

ふつうの `cargo test` が動かす 40 局ずつの実行は、同じ回で `natural both agents: games=80 capped=0 boundaries=7923 jumps=0 outpost_turns=141 possessed_turns=12 lapsed=6 ends=80 ends_with_turns_waiting=1 ties=4 wrong=0 seconds=0.1` を出した。テストの形（最適化なし）でこのテストだけを1回動かすと `seconds=1.3` と `finished in 1.28s` を出した（load average 4.92）。

全範囲（`the_turn_sequence_holds_for_every_order_of_plays`、鍵ごとに最大 64 の証人）の出力:

- `auto_single` を切った時: `full auto_single=false: keys=20 witnesses=1280 transitions=163840 keys_with_several_witnesses=20 witness_pairs=1260 outcomes_compared=161280 key_mismatches=0 panics=0 seconds=2.6` と `full auto_single=false: longest_queue=3 ends=81920 ends_with_turns_waiting=78848 ties=81920 turns_with_no_decision=0 most_turns_per_step=1 several_waiting=12288 choice_dependent=0 boundaries_unobserved=0 possessed_decisions=526848`。性質ごとの `checked` と `violations` は、P1 81920 と 0、P2 81920 と 0、P3 81920 と 0、P4 1561472 と 0、P5 81920 と 0、P6 1397632 と 0、P7 81920 と 0、P8 81920 と 0。
- `auto_single` を入れた時: `full auto_single=true: keys=20 witnesses=1208 transitions=231936 keys_with_several_witnesses=20 witness_pairs=1188 outcomes_compared=228096 key_mismatches=0 panics=0 seconds=4.0` と `full auto_single=true: longest_queue=3 ends=77312 ends_with_turns_waiting=74240 ties=77312 turns_with_no_decision=77312 most_turns_per_step=2 several_waiting=17664 choice_dependent=0 boundaries_unobserved=30144 possessed_decisions=369243`。P1 154624 と 0、P2 231936 と 0、P3 154624 と 0、P4 1287545 と 0、P5 201792 と 0、P6 1008441 と 0、P7 77312 と 0、P8 77312 と 0。

数の読み方:

- `keys` はたどり着いた鍵の数、`witnesses` は証人の数（全部の遷移を動かした状態の数）、`transitions` は証人の数と1節点の遷移の数（切った時 128、入れた時 192）の積である。`witness_pairs` は最初の証人と比べた証人の数、`outcomes_compared` はそこで比べた遷移の数である。入れた時の証人が 1,280 に届かないのは、鍵によっては、外した部分の組が 64 通りもなかったためである。
- `longest_queue=3`: 列は、どのフレームの後でも 3 項目を超えなかった（容量 4）。
- `ends_with_turns_waiting`: 終わりの遷移のうち、文書の上で追加ターンが待っていたもの。そのどれでも、ターンは始まらなかった（P7）。
- `ties`: 終わりのうち同点だったもの（両方 28 点なので全部）。
- `turns_with_no_decision`: 決定を1つも返さないターンを挟んだ遷移。`most_turns_per_step=2` は、1回の `step` が始めたターンの最多である。
- `several_waiting` と `choice_dependent`: 上の「性質」の節の終わり。

縮めた実行（`the_turn_sequence_holds_in_the_reduced_scope`、同じ遊び方で鍵ごとに最大 3 の証人）は、ふつうの `cargo test` が動かす。同じ実行で `reduced auto_single=false: keys=20 witnesses=60 transitions=7680 keys_with_several_witnesses=20 witness_pairs=40 outcomes_compared=5120 key_mismatches=0 panics=0 seconds=0.1` と `reduced auto_single=true: keys=20 witnesses=60 transitions=11520 keys_with_several_witnesses=20 witness_pairs=40 outcomes_compared=7680 key_mismatches=0 panics=0 seconds=0.2` を出し、8つの性質はどれも `checked` が 0 でなく `violations=0` だった。bf4ee1d で（照合を足す前で、テストは4つだった）、テストの形（最適化なし）で同じコマンドから `--release` を外して1回動かすと、4つのテストが通り（`test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 386 filtered out; finished in 505.65s`、`real 508.50`）、印字した `seconds` は縮めた実行が 2.8 と 4.4、全範囲が 56.9 と 80.0、レビュー A の鍵が 13.8 だった（数は release と同じ）。最初の load average は 13.39 だった。全部の実行は 20 秒を超えるので、ふつうの `cargo test` には縮めた実行と 40 局の照合だけを入れ、ほかの4つは `#[ignore]` にして、release で動かす。

鍵の成分を1つずつ外した実行（`the_check_catches_each_component_left_out_of_the_key`、全範囲、64 の証人）は、どれも `key_mismatches` が 0 でなかった。

| 外した成分 | 切った時 | 入れた時 | 落ちた比べ（切った時の数） |
|---|---|---|---|
| `ExtraTurns::queue` | `keys=12 ... key_mismatches=8392` | `keys=12 ... key_mismatches=10392` | 文書の状態 200、後の文書の状態 6144、次のターン 2048 |
| `Turn::player` | `keys=16 ... key_mismatches=6500` | `keys=16 ... key_mismatches=7616` | 文書の状態 100、次の鍵 1168、次のターン 5232 |
| `Turn::kind` | `keys=16 ... key_mismatches=80` | `keys=16 ... key_mismatches=69` | 文書の状態 80 だけ |
| `Turn::previous_was_mine` | `keys=18 ... key_mismatches=1715` | `keys=18 ... key_mismatches=3492` | 文書の状態 35、次のターン 1680 |
| `Tokens::normal_turns` | `keys=12 ... key_mismatches=20640` | `keys=12 ... key_mismatches=21616` | 文書の状態 160、後の文書の状態 9088、次のターン 1152、勝者 10240 |

最初の例（印字のまま）: `ExtraTurns::queue` を外すと、P0 の Outpost のターンという同じ鍵に、P1 の Possession のターンが待つ状態と待たない状態が入り、何も使わない遷移で、一方は P1 の通常のターン、他方は P1 の Possession のターンに進んだ。

## 植えた誤り

本物のコードの写しに誤りを1つずつ植え、`cargo test --release --locked --lib verify_turns::tests::the_turn_sequence_holds_in_the_reduced_scope -- --nocapture` を動かした（未追跡の `scratch/plants.py`。`engine/` を写して1か所を書き換え、元の木は変えない）。どれも1つ以上の性質が落ちた。書き換えた所、落ちた性質、印字された反例（最初の1つ）を書く。反例の「P0's normal turn」などは、ゲームの言葉で書いたターンの並びである。

| 植え | 書き換えた所 | 落ちた性質（切った時、入れた時） | 反例（印字のまま） |
|---|---|---|---|
| 列の容量を 2 | `turn.rs` の `ExtraTurns::queue` | P1（864、1728）、入れた時は P3 も | `P0's normal turn plays Outpost, Possession; P0's Outpost turn plays Outpost, Possession; then 1 extra turns dropped; waiting [] where the documents leave [[(1, 2)]]` |
| Possession の2枚目からも列に足す（回数を足す決まり） | `run_step` の `Step::ExtraTurn` | P1（1920、2640） | `P0's normal turn plays Possession twice; then 0 extra turns dropped; waiting [(1, 2)] where the documents leave [[]]` |
| Outpost の制限を外す | `ExtraTurns::take` | P2（1440、1440）、P3、P5 | `P0's normal turn plays Outpost; P0's Outpost turn plays Outpost; then P0's Outpost turn followed P0's Outpost turn, which itself followed a turn of the same player` |
| Possession の制限を外す | `ExtraTurns::take` | P2（768、768）、P3、P5 | `P0's normal turn plays Outpost, Possession; P0's Outpost turn plays Possession; P1's possessed turn (P0 decides) plays nothing; then P1's possessed turn (P0 decides) followed P1's possessed turn (P0 decides)` |
| Possession の制限をプレイヤーを問わず数える | `ExtraTurns::take` | P3（1416、3264） | `P0's normal turn plays Possession; P1's possessed turn (P0 decides) plays Possession; then the engine took P1's normal turn where the documents name P0's possessed turn (P1 decides)` |
| 待つターンを予約された順に取る（Q-0011 の回答） | `ExtraTurns::take` | P1（576、576）、入れた時は P2、P3 も | `P0's normal turn plays Outpost, Possession (the next hands hold a Village); P0's Outpost turn plays Outpost; then the engine took P0's Outpost turn where the documents name P1's possessed turn (P0 decides) then P1's normal turn` |
| Outpost を Seaside2nd の版に戻す（3枚と追加ターンを条件が合う時だけ） | `outpost.rs` の `play` | P4（2880、4248） | `P0's normal turn plays Outpost; P0's Outpost turn plays Outpost; then after P0's Outpost turn P0's hand is 5 cards, where 3 were drawn and 0 more at the start of its turn` |
| Outpost の手札を 4 枚 | `outpost.rs` の `play` | P4（2304、2592） | `P0's normal turn plays Outpost; then after P0's normal turn P0's hand is 4 cards, where 3 were drawn and 0 more at the start of its turn` |
| 操られた人が自分の Possession のターンを決める | `start_turn` の `Turn::controller` | P4（1536、2304） | `P0's normal turn plays Possession; P1's possessed turn (P0 decides) plays nothing; then Turn(Action) for P1 was answered by P1 in P1's possessed turn (P0 decides)` |
| 追加ターンが来ない Outpost も場に残す | `outpost.rs` の `play` | P5（1440、2808） | `P0's normal turn plays Outpost; P0's Outpost turn plays Outpost; then after the Clean-up of P0's Outpost turn P0 has in play Outpost, Caravan, Throne Room, Possession, Village [1, 0, 0, 0, 0], the documents [0, 0, 0, 0, 0]` |
| Throne Room の連なりを不動点までたどって残す | `zones.rs` の `Zones::staying` | P5（960、1524） | `P0's normal turn plays Throne Room on Throne Room on two Caravans; then after the Clean-up of P0's normal turn P0 has in play Outpost, Caravan, Throne Room, Possession, Village [0, 2, 2, 0, 0], the documents [0, 2, 1, 0, 0]` |
| 決定を返さなかったターンの次も、最初の決定を返さない（A1 を外す） | `start_turn` の `Turn::return_first` | 入れた時だけ P6（3840）、P3、P4、P5 も | `P0's normal turn plays nothing; then the turn panicked: 1000 cards drawn in one transition: a step that does not return` |
| 追加ターンが待つ間は終わりを判定しない | `end_turn` | P7（3696、3696）、入れた時は P4、P8 も | `P0's normal turn plays Possession and the Province pile runs out; then the Province pile ran out and after the turn: over=false, turn 2 (was 1), P0's next hand 5` |
| 追加ターンも同点の判定に数える | `start_turn`（`Tokens::normal_turns`） | P8（1152、1152）、P3 も | `P0's normal turn plays Possession; P1's possessed turn (P0 decides) plays nothing and the Province pile runs out; then the game ended 28 to 28 points with the winner None; P0 has had 1 normal turns more than P1, so the winner is Some(1)` |

括弧の数は、その性質が落ちた遷移の数である（`violations=`）。A1 を外す植えは、`auto_single` を切った時には働かないので、切った時は落ちない。どの植えでも、元の木は `git diff` で変わっていない。植えの出力は未追跡の `scratch/plants/<名前>.out` にある。

性質ごとに、少なくとも1つの植えが落とした: P1 は列の容量、回数を足す決まり、予約された順。P2 は2つの制限を外す植え。P3 はプレイヤーを問わない制限と予約された順。P4 は Outpost の古い版、4枚の手札、操られた人が決めること。P5 は追加ターンが来ない Outpost と Throne Room の連なり。P6 は A1 を外す植え。P7 は終わりの判定を飛ばす植え。P8 は追加ターンを数える植え。

### 同じ植えを3つの確かめで（PR 22 の直し）

植えを、探索の2つのテスト（縮めたもの、全範囲）と自然な対局の照合の2つのテスト（手ごとに 40 局、20,000 局）で、release で動かした（未追跡の `scratch/plants.py`。`cargo test --release --locked --lib -- verify_turns::tests::the_turn_sequence_holds verify_turns::natural -- --include-ignored --nocapture` を各写しで1回）。上の 14 は、Spec を照合と分け合う形に直した後も、探索の2つのテストで全部落ちた。照合の数は `natural ... both agents` の行の `wrong=`（違いのあった境目の数）である。

| 植え | 照合 40 局 | 照合 20,000 局 |
|---|---|---|
| 列の容量を 2 | 通る | 通る |
| 回数を足す決まり | 通る | 落ちる（114） |
| Outpost の制限を外す | 落ちる（5） | 落ちる（2134） |
| Possession の制限を外す | 通る | 通る |
| プレイヤーを問わない制限 | 通る | 落ちる（456） |
| 予約された順 | 通る | 落ちる（1） |
| Outpost の古い版 | 落ちる（8） | 落ちる（3249） |
| 4枚の手札 | 落ちる（152） | 落ちる（71634） |
| 操られた人が決める | 落ちる（5） | 落ちる（3863） |
| 追加ターンが来ない Outpost も残す | 落ちる（6） | 落ちる（3076） |
| Throne Room の連なり | 通る | 落ちる（28） |
| A1 を外す | 通る | 通る |
| 待つ間は終わりを判定しない | 落ちる（1） | 落ちる（963） |
| 追加ターンも同点に数える | 落ちる（28） | 落ちる（15839） |

照合が通した3つは、自然な対局で起きない場合にだけ働く。3つ待つ列（容量 2 は3つ目を落とす）、あるプレイヤーの追加ターンの直後にそのプレイヤーの Possession のターンが来る順、決定を返さないターン（`jumps=0`）である。20,000 局の照合は 14 のうち 11 を、CI が動かす 40 局の照合は 8 を落とした。探索は3つとも落とす。

PR 22 のレビューが探索を通ると示した3つ（`turn.rs` の `start_turn` と `cleanup_discard` を書き換える）は、探索の2つのテストを今も通り、照合で落ちた。

| 植え | 探索 | 照合 40 局 | 照合 20,000 局 | 最初の例（印字のまま、前の通常のターンを略す） |
|---|---|---|---|---|
| ターン 12 からは Possession のターンを行わない | 通る | 落ちる（5） | 落ちる（3863） | `... P0's normal turn plays Caravan; P1's normal turn plays Possession; then the engine took P0's normal turn where the documents name P0's possessed turn (P1 decides)` |
| 捨て札が 20 枚以上なら Outpost のターンを行わない | 通る | 落ちる（19） | 落ちる（10609） | `... P1's normal turn plays Outpost; then the engine took P0's normal turn where the documents name P1's Outpost turn` |
| Outpost の3枚を混ぜ直さずに引く | 通る | 落ちる（16） | 落ちる（7586） | `... P1's normal turn plays Outpost; then P1's hand is 2 cards with 0 in its deck and 53 in its discard pile, where the documents draw 3` |

### Kani の植え

`turn.rs` に1つずつ植え、2つの証明を動かした（未追跡の `scratch/kani_plants.py`、`cargo kani --harness <名前>`）。どの植えも、少なくとも1つの証明が `VERIFICATION:- FAILED` になった。

| 植え | 落ちた証明 | 落ちた確かめ（印字のまま） |
|---|---|---|
| Outpost の制限を、直前が Outpost のターンの時だけにする | `take_hands_out_only_what_the_limits_allow` | `a turn the 2023 limits forbid` |
| Possession の制限をプレイヤーを問わず数える | `take_hands_out_only_what_the_limits_allow` | `a turn left untaken that was allowed` |
| `end_turn` の空きの確かめを外す | `end_turn_keeps_every_turn_earned_or_counts_it_dropped` | `Inline capacity {N} exceeded: a bound in the capacity table is wrong` |
| `dropped` を数えない | `end_turn_keeps_every_turn_earned_or_counts_it_dropped` | `dropped counts exactly the turns that did not fit` |
| 相手の待つターンを先に探す | `take_hands_out_only_what_the_limits_allow` | `the other player's turn before the previous player's` |
| Possession のターンを Outpost のターンより先に列に入れる | `end_turn_keeps_every_turn_earned_or_counts_it_dropped` | `an earned turn joins the end, the Outpost turn first` |

空きの確かめを外す植えは、列が 4 に満ちた時にだけ働く。探索と照合では列は 3 を超えないので、この植えでは2つとも通る（下の「スキルに従った試し」）。

### スキルに従った試し

この単位の作業者が `.claude/skills/verify-turn-sequence/SKILL.md` に従って、その手順だけで1回試した: `previous_was_mine` から最初のターンの確かめ（`prev.number > 0`）を外す変更を本物の木に入れると、スキルの差分のコマンドがその変更を示し、スキルのコマンドは `reduced auto_single=false: P3 ... violations=48` と反例 `P0's normal turn plays Outpost; then the engine took P1's normal turn where the documents name P0's Outpost turn` を出して落ちた（`test result: FAILED. 1 passed; 3 failed`）。変更を外すと `git diff --exit-code engine/src/turn.rs` は何も出さず、同じコマンドは `test result: ok. 4 passed` に戻った。この時、スキルの差分のコマンドがコミット済みの変更しか見ていなかったので、作業中の変更も見るように直した。

この直しでも、書き終えたスキルに、その手順だけで2回従った。

- 照合だけが落とす変更: `cleanup_discard` で、ターン 20 より後は Outpost の後も5枚引く。スキルの差分のコマンドが `turn.rs` を示し、スキルのコマンドは `test result: FAILED. 4 passed; 2 failed` を出した。探索の4つのテストは通り、照合の2つが `the hand` で落ちた（40 局で `wrong=123`、20,000 局で `wrong=63087`。例 `P0's normal turn plays Outpost; then P0's hand is 5 cards with 10 in its deck and 16 in its discard pile, where the documents draw 3`）。スキルの「Reading a failure」の、照合だけが落ちたら手で置いた部分に頼る変更だ、という項に行き着いた。この時、反例にターンの番号がなく、ターン 20 を境にすることが読めなかったので、照合の反例の各ターンに番号を入れた（`P0's normal turn (turn 23) plays ...` の形）。
- Kani だけが落とす変更: `ExtraTurns::end_turn` の空きの確かめを外す（`if false`）。スキルのコマンドは `test result: ok. 6 passed` で通り、`cargo kani` は `end_turn_keeps_every_turn_earned_or_counts_it_dropped` で `Failed Checks: "Inline capacity {N} exceeded: a bound in the capacity table is wrong"` と `Complete - 1 successfully verified harnesses, 1 failures, 2 total.` を出した。スキルに書いた値の取り出し（`--concrete-playback=print`）は Kani 0.68.0 では `-Z concrete-playback` が要ると断られたので、スキルのコマンドを直した。直したコマンドは、落ちる値を組んだ単体テストを出した。
- どちらも、変更を戻すと `git diff --exit-code engine/src/turn.rs` は何も出さなかった。

## 手で作った型との比べ

- PR 21 のレビュー A の型（`review_turns.rs`、ブランチの外）は、同じ遊び方（Throne Room で Throne Room を使う組を除く 48 通り、`auto_single` は切った時）を、細かい鍵（この検証の鍵に、通常のターンの数の差、各プレイヤーの場の札、保留効果、前のターン、文書の待つターンを足したもの）で合わせ、`closure: nodes=433 transitions=41568 ends=20784` を出した。この検証の手の置き方で同じ鍵を使うと（`reviewer_a_s_closure_in_this_harness`）、`reviewer key: keys=433 witnesses=433 transitions=41568 keys_with_several_witnesses=0 witness_pairs=0 outcomes_compared=0 key_mismatches=0 panics=0 seconds=0.6` と `reviewer key: longest_queue=3 ends=20784 ...`（上の実行の同じ回） を出した。節点と遷移の数は同じである。この検証の鍵では、同じ範囲が 20 の鍵に閉じる。レビュー A の鍵の残りの部分のうち、場の札と保留効果がターンの並びに効かないことは、上の証人の比べで確かめた。前のターンの種類は証人を選ぶ組に入れていない。
- `turn.rs` の型のテスト（`the_queue_takes_the_turn_the_page_s_rule_takes`、`an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s`）は `ExtraTurns` だけを手で組んだ点で動かす。この検証はそれに加えて、カードの使用、Clean-up、A1、ゲームの終わり、同点の決まりを本物の手順で通し、`auto_single` を入れた時の決定を返さないターンも含める。
- 新しく見つけた誤りはない。手の型が言っていたことは、本物の状態でも成り立った。

## 確かめていないこと

- 範囲の外の全部（上の「範囲」）。とくに、1ターンの中の使う順、獲得（Possession のターンで操る人に行くこと）、3つの山の終わり、3人以上。
- `auto_single` を入れた時、決定を返さないターン（上の「数」の節の `turns_with_no_decision`）の直前のターンが同じプレイヤーのものだと、その直前のターンの Clean-up の後の手札と場は、次の節点では見えない（`boundaries_unobserved`）。同じ節点から同じ組を、次の手札に Village を入れて動かす遷移では、その Clean-up の後に節点があり、手札と場を確かめている。2つの遷移は、ターンのプレイヤーの次の手札の1枚と相手の手札に Village があるかだけが違う。この2つが同じ Clean-up を通ることは推論で、比べてはいない。
- 証人にならなかった状態。鍵が足りることは、各鍵の最大 64 の証人と全部の遷移で確かめた。
- 文書の規則そのものが正しいか（Q-0011、Q-0016、Q-0017、Q-0018 はユーザーに確かめ中）。この検証は、エンジンが文書の読みどおりに動くことを確かめる。
- 探索が手で置く部分（上の「通った時に言えること」）は、自然な対局の照合が、対局が出会った場合だけを確かめる。照合は決定を返さないターンと3つ待つ列に出会わず、その2つは探索だけが確かめる。
- 照合は、1ターンに何を使ったかを決定の流れから数える。`auto_single` を入れた対局で Throne Room が Throne Room を使った境目（`thrones_unseen=1242`）では、Throne Room の枚数を比べていない。決定を返さないターンを挟んだ境目では、手札と場を比べていない（全部の実行では 0 回）。
- Kani の証明は、列の2つの関数だけについてである。入力の列は 4 項目まで（容量）、`dropped` は 254 未満から始める（255 で止まる数え方なので）。どのターンを文書が待たせるか、カードの使用、Clean-up、A1、終わりは言わない。CI は Kani を動かさない。

## 次の対象の候補

観測（`observe.rs`）が、Possession のターンの間に操る人へ見せる札と見せない札。今は二つの世界の検査が見る側ごとに標本で確かめている。同じ明示的な状態探索で、Possession のターンの全部の遷移について、見る側の観測が等しい2つの世界を作って比べられる。新しい道具は要らない。
