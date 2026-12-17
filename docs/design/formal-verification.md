# 形式的な検証: 追加ターンのあるターンの並び（M1）

エンジンが追加ターン（Outpost のターンと Possession のターン）を含むターンの並びを、文書の決まりどおりに進めるかを、3つの確かめで調べた。1つ目は、決めた範囲の遊び方の順を全部たどる探索で、各状態を手で置いてから動かす（下の「手で置いたもの」と「鍵」）。2つ目は、誰も手で置かない自然な対局の照合で、同じ文書の決まり（`Spec`）とターンの境目ごとに比べる（下の「自然な対局との照合」）。3つ目は、待つ追加ターンの列の関数を、たどり着けない列も含めて Kani で証明するもの（下の「Kani による列の証明」）。どれも1つでは足りず、互いの穴を埋める。検証は本物のエンジンの状態を動かして行い、手で作った型はエンジンの横に置かない。コードは `engine/src/verify_turns.rs`、`engine/src/verify_natural.rs`、`engine/src/turn.rs` の末尾の `#[cfg(kani)] mod proofs`、次に変える作業者が読む手順は `.claude/skills/verify-turn-sequence/SKILL.md` にある。ルールの出典は [docs/rules/turn-structure.md](../rules/turn-structure.md) の手順 1、10、11 と A1、[docs/rules/cards/seaside.md](../rules/cards/seaside.md)、[docs/rules/cards/alchemy.md](../rules/cards/alchemy.md)、[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0011、Q-0016、Q-0017、Q-0018 である。数はどれも、書き添えたコマンドの1回の実行の出力である。

## 道具と、それが答えること

問いは「どの順でカードを使っても、エンジンは規則が許すターンを取るか」である。状態は小さく、順は多い。この単位を始めた時、この機械にはモデル検査の道具（TLC、Apalache、Kani）がなかった。問いはコードそのものについてで、状態も小さいので、本物のエンジンの状態を全部たどる明示的な状態探索を選んだ。2026-12-17 に、ユーザーの許しを得て Kani 0.68.0 と TLC が入った（`.orchestrate/tools/README.md`、リポジトリの外）。探索を選んだ理由は今も変わらない。Kani は、列の関数を、たどり着けない列も含めて全部の入力で確かめる部分に使った（下の「Kani による列の証明」）。

- 1つの節点は、あるターンが最初に返した決定で止まった本物の `State` である。
- 1つの遷移は、その節点から1ターンを本物のカードの使用で進め、`State::step` を、後のターンが決定を返すかゲームが終わるまで呼ぶ。
- 状態は鍵（下の「鍵」）で合わせ、新しい鍵が出なくなるまでたどる。深さの上限はない。たどり着く鍵の集まりが閉じるので、範囲の中のどれだけ長い遊び方にも性質が成り立つと言える。ただしそれは、確かめるコードが、鍵と、証人が変える部分の外を読まない時に限る（下の「鍵」の「通った時に言えること」）。
- 各遷移で8つの性質を確かめる。比べる相手は、文書から書いた次のターンの決まり（`Spec`）と、性質の文そのものである。`Spec` は `ExtraTurns` を写したものではない。手札の枚数、Caravan が次のターンに引く枚数、場に残る札、同点の決まり、操られたターンで答える人も `Spec` に書き、探索と自然な対局の照合が同じものを使う。未決の質問の読みを変える時に書き換える所は、下の「2回目のレビューの直し」の表にある。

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
4. Outpost を使ったターンの次の手札は3枚、ほかは5枚で、Caravan を1回使うごとに、持ち主の次のターン（種類を問わず、間に誰のターンがあっても）の始めに1枚多く引く。少なくてよいのは、山札と捨て札がどちらも空の時だけである。Possession のターンの決定は全部、操る人が答える。害: 手札の枚数が違う。操られた人が自分のターンを決める。コード: `cards/seaside/outpost.rs` の `play`、`cards/seaside/caravan.rs` の `play` と `NextTurn::resume`、`cleanup_discard`、`Step::CleanupDraw`、`start_turn`（`Turn::controller`、残す保留効果、ターンの始めの窓）、`end_turn`、`Window`、`frame.rs` の `State::actor`。獲得が操る人に行くことは、範囲のカードが獲得しないので確かめていない。確かめ方は、比べるものごとに次のとおり。
   - Clean-up の手札（3枚か5枚）: 次のターンが他のプレイヤーのものなら、次の決定で比べる。探索と照合の両方。
   - 次のターンの手札: そのターンの始めの窓を過ぎた最初の決定で（Caravan の引きはそこまでに済む）、ターンが始まった時に持っていた枚数と、自分の使った記録から数えた引く枚数（`Spec::owed`）の和と比べる。エンジンの保留効果は読まない。持っていた枚数は、前のターンが自分のものならその Clean-up の手札である。そうでなければ、探索では、その遷移で手で置いた後の手札（引く枚数は節点の `owed` が運ぶ）、照合では、ターンが始まる前の最後の決定での手札である。照合は、他のプレイヤーの Action のフェイズの決定から1回の `step` でターンが始まった時には比べない。その `step` の中で、見えないまま手札が変わりうるからである（`start_hands_unseen`、全部の実行で 24）。決定を返さないターンの後も比べない。探索では、ターンの始めの選択で止まった節点の写しに Village を1枚手札に入れてから（数えない）始めの選択に答え、`auto_single` を入れた時もターンが Action の決定で止まるようにする。
   - 答える人: 探索と照合の両方。
5. 各 Clean-up の後、ターンのプレイヤーの場には文書が残すと言う札だけがある。Outpost はそのターンが次に来る時だけ、Caravan は全部、Throne Room は、残る Duration を少なくとも1枚直接使ったものが1枚ずつ（ほかに何を使っても1枚。Throne Room だけを使い、その Throne Room が Duration を使った時は残らない）。害: 札が山札の巡りから外れる、または早く戻る。コード: `zones.rs` の `Zones::staying` と Clean-up の移動、`outpost.rs` の `play`、`cards/seaside/caravan.rs` の `play`、`cards/dominion/throne_room.rs` の `Choose::resume`、`run_step` の `Step::Play`（`keeps`）、`start_turn`、`end_turn`。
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
- ターンの境目ごとに比べること: 次のターンと待つターン（`Spec::next`。1回の `step` が2ターン始めたら、間のターンも開く。待つターンは並びを問わずに比べる）、終わったターンのプレイヤーの手札（次のターンが他のプレイヤーのものなら、次の決定で `Spec::hand` の 3 枚か 5 枚と比べる。少なくてよいのは、山札が空で、捨て札が、Possession のターンで脇に置かれて Clean-up の後に戻った札の数以下の時だけ）、次のターンのプレイヤーの手札（そのターンの始めの窓を過ぎた最初の決定で、上の性質 4 のとおりに比べる）、場に残る札（`Spec::in_play_after`。ほかの札が残っていないことも見る）、ゲームの終わり（条件を満たしたターンで終わり、その前の境目では満たしていない）、同点の決まり（`Spec::winner`）、各決定に答える人（`Spec::actor`）。1回の `step` が始めたターンが 3 以上でも落とす。
- 1ターンに何を使ったかは、決定の流れから数える（行動フェイズで使う札、Throne Room が選ぶ札、Vassal が使う札）。Throne Room で Throne Room を使い、`auto_single` を入れた時は、強制された選択が返らないので、どの Throne Room が何を使ったか分からない。その境目では Throne Room の枚数を比べない（`thrones_unseen`）。
- 数え: 対局、境目、Outpost のターン、Possession のターン、行われずに消えたターン（`lapsed`）、終わり、ターンが待ったままの終わり、同点、Clean-up の手札（`hands`）、足りなかった手札、ターンの始めの手札（`start_hands`）、そのうち引く枚数が 1 以上のもの（`owed_draws`）とその中で間に他のプレイヤーのターンがあったもの（`owed_after_another_turn`）、比べなかったターンの始め（`start_hands_unseen`）、場、決定、Possession のターンの決定。3行目に、境目で見た最も遅いターン（`max_turn`）、最も多い捨て札（`max_discard`）、最も少ない山札（`min_deck`）を出す。違いは種類ごとに数、その種類が破る性質、その性質の文が立つ未決の質問、最初の例を出す。テストは、違いが1つでもあれば落ちる。どれかが 0 なら落ちる数（ガード）は、下の「2回目のレビューの直し」に書く。
- 種: `NATURAL_SEED`（10進か `0x` の16進。既定は `0x7475726e`）で対局の種を変えられ、全部の実行では `NATURAL_GAMES` で手ごとの対局の数も変えられる。違いを探す時に使う。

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

この節の数は 7022ef0 のものである。照合の Throne Room と Caravan の比べを直した後の数は、下の「2回目のレビューの直し」の「この回の数」にある。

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

## 2回目のレビューの直し（PR 22）

PR 22 の2回目のレビューは、確かめの側に3つの穴を見つけた。エンジンの振る舞いは変えていない。

### 照合が正しいエンジンに出した違い

Throne Room で Throne Room を使い、内側の Throne Room が、そのターンの最初の Outpost と Caravan を使うと、照合は内側の Throne Room を2回数え、Outpost のターンの前に場に残る Throne Room を 2 枚とした。エンジンと seaside.md では 1 枚である。`Played` が、最初の Outpost を Throne Room が使ったかと、Caravan を使った Throne Room の数を別々に持ち、同じ Throne Room が両方に入ったためである。レビューが自分の変更を入れた対局（対局 17585）で出会い、組んだ場合で `[1, 1, 2]` を出した。

直し: `Played` は、使った Throne Room を1枚ずつ、直接使った札のうち場に残りうるもの（そのターンの最初の Outpost、Caravan）とともに持つ（`Throne`）。`Spec::in_play_after` は、残る Duration を少なくとも1枚直接使った Throne Room を、1枚につき1回数える。1枚の Throne Room が最初の Outpost を2度選ぶことはない。Throne Room は使うたびに手札から札を選び、最初の Outpost は選ばれた時に場に出るので、2度目に選べる Outpost は別の札で、それは残らない。

この場合と隣の場合を、手で組んだ対局で、照合と同じく決定から `Played` を読んで確かめるテストを足した（`natural::tests`、`auto_single` は切る）。どれも、次は P0 の Outpost のターンである。

| テスト | 使う順 | 文書（Outpost、Caravan、Throne Room） | エンジン |
|---|---|---|---|
| `an_inner_throne_room_on_the_first_outpost_and_a_caravan_stays_once`（レビューの場合） | Throne Room、Throne Room、Outpost、Caravan | `[1, 1, 1]` | `[1, 1, 1]` |
| `an_inner_throne_room_on_a_second_outpost_and_a_caravan_stays_for_the_caravan` | Village、Outpost、Throne Room、Throne Room、Outpost、Caravan | `[1, 1, 1]` | `[1, 1, 1]` |
| `an_inner_throne_room_on_two_outposts_stays_once` | Throne Room、Throne Room、Outpost、Outpost | `[1, 0, 1]` | `[1, 0, 1]` |
| `two_inner_throne_rooms_each_on_one_duration_card_both_stay` | Throne Room、Throne Room、Outpost、Throne Room、Caravan、Village | `[1, 1, 2]` | `[1, 1, 2]` |

ほかに違いを出す所がないかを、照合の全部の実行を、PR の種のほかに種 1 から 5 で（手ごとに 20,000 局）、PR の種で1回、手ごとに 100,000 局で動かして探した。どれも `wrong=0` だった（`NATURAL_SEED=<種> cargo test --release --locked --lib natural::tests::the_turn_sequence_holds -- --include-ignored --nocapture` を種ごとに1回、`NATURAL_GAMES=100000` で1回）。

| 種 | 全部の実行の1行目（両方の手） |
|---|---|
| 1 | `games=40000 capped=0 boundaries=3910767 jumps=0 ... wrong=0` |
| 2 | `games=40000 capped=0 boundaries=3915922 jumps=0 ... wrong=0` |
| 3 | `games=40000 capped=0 boundaries=3912734 jumps=0 ... wrong=0` |
| 4 | `games=40000 capped=0 boundaries=3915927 jumps=2 ... wrong=0` |
| 5 | `games=40000 capped=0 boundaries=3914737 jumps=2 ... wrong=0` |
| PR の種、手ごとに 100,000 局 | `games=200000 capped=0 boundaries=19579222 jumps=1 outpost_turns=336166 possessed_turns=56924 lapsed=16283 ends=200000 ends_with_turns_waiting=4759 ties=10820 wrong=0 seconds=217.2` |

100,000 局の実行は、ほかに `start_hands=19379117 owed_draws=389142 owed_after_another_turn=376216 start_hands_unseen=105 thrones_unseen=6141` と `max_turn=205 max_discard=103 min_deck=0` を出した。種 4、5 と 100,000 局では、決定を返さないターンにも出会った（`jumps`）。

### Caravan の次のターンの引き

性質 4 は Caravan の引きを含むと言いながら、照合も探索も、引く枚数をエンジンの保留効果から読んでいた。そのため、間に相手のターンがあり `auto_single` を切った時に、持ち主の普通のターンの始めの引きを失う植えが、どの確かめも通った。今は、持ち主の次のターンの始めの窓を過ぎた最初の決定で、ターンが始まった時の手札と、自分の使った記録から数えた引く枚数（`Spec::owed`）の和と比べる。比べ方は上の性質 4 にある。照合の全部の実行（PR の種）では、`start_hands=3875140 owed_draws=76162 owed_after_another_turn=73631 start_hands_unseen=24` だった。引く枚数が 1 以上のターンの始めのうち 73,631 は、間に他のプレイヤーのターンがあったものである。

### 未決の質問の読み

4つの読みを、写しで1つずつ反対の選択肢に変えた（下の植えの表と同じ実行）。

| 質問と変えた読み | 書き換えた所 | 落ちたもの（縮めた探索、照合 40 局 / 20,000 局） |
|---|---|---|
| Q-0011、ユーザーの回答（列全部を予約された順に） | 1 か所: `Spec::next` の `first` を `pool` の先頭だけにする | P1 が切った時 576、入れた時 576、P3 が入れた時 576。照合は 40 局で通り、20,000 局で `the turns left waiting` 1 |
| Q-0016 の B（Outpost は自分のターンの Clean-up で捨てる） | 1 か所: `Spec::in_play_after` の `outpost` | P5 が 864 と 864。`what stays in play` 141 / 66864 |
| Q-0017 の B（そのプレイヤー自身のターンの並びで数える） | 4 か所、どれも `Spec` の中: 欄 `last: [u8; 2]`、`Spec::start` の初めの値、`Spec::then` の更新、`Spec::allowed` の `P => self.last[t.0 as usize] == N` | P2 が 216 と 864、P3 が 216 と 1080。`the next turn` 1 / 413 |
| Q-0018 の B（操られたターンの直後の Outpost のターンは行わない） | 1 か所: `Spec::allowed` の `O` の行 | P2 が 864 と 864、P3 が 864 と 1728。`the next turn` 1 / 449 |

Q-0011 を1か所にするため、`Spec` は待つターンを予約された順のまま持ち、エンジンの列と比べる時は両方を並べ替える（`sorted`）。P2 も `Spec::allowed` で判定するようにしたので、Q-0017 と Q-0018 を変えると P2 も落ちる。Q-0017 は1か所にできなかった。各プレイヤーの最後のターンの記録は、今の読み（A）では文書の状態に入らないので、それを `Spec` に置くと、鍵が正しく合わせる証人どうしで `Spec` が違ってしまう。記録だけを足した写し（上の4か所のうち前の3つ、読みは A のまま）で、全部の範囲の探索は `key_mismatches=10695` と `9101`（文書の状態の違い）で落ちた。B にする時はエンジンにも同じ記録が要り、それを `Key` にも入れることになる。

違いの行は、その違いが破る性質と、その性質の文が立つ未決の質問を名指す。探索は `counterexample (Q-0011 (Spec::next), Q-0017 and Q-0018 (Spec::allowed)): ...` の形、照合は `the next turn (413; P3, Q-0011 (Spec::next), Q-0017 and Q-0018 (Spec::allowed)): ...` の形である（`READINGS` と照合の `KINDS`）。読みに立たない性質（P4、P6、P7、P8）は `no open question` と出す。

### 出力とガード

- 照合の出力の3行目に、境目で見た最も遅いターン（`max_turn`）、最も多い捨て札（`max_discard`）、最も少ない山札（`min_deck`）を出す。スキルの「対局がその場合に届いたかを出力で見る」は、これでできる。PR の種の全部の実行では `max_turn=202 max_discard=94 min_deck=0` だった。
- ガード（どれかが 0 なら落ちる数）を、小さい実行と全部の実行で分けた。PR の種と種 1 から 5 の6つで、手ごとに 40 局の実行の数の最小は、`games` 80、`boundaries` 7733、`outpost_turns` 110、`possessed_turns` 12、`possessed_decisions` 41、`owed_draws` 117、`owed_after_another_turn` 115、`lapsed` 2、`ties` 3、`ends_with_turns_waiting` 0（種 3）、`short_hands` 0 だった。最小が 10 以上の前の7つだけを小さい実行のガードにし、後の4つは全部の実行だけのガードにした。種 3 では、前のガードのままなら、小さい実行が `natural: no ends_with_turns_waiting in these games` で落ちた（エンジンの誤りなしに CI が落ちる例）。全部の実行（手ごとに 20,000 局）では、6つの種のどれでも、どの数も 93 以上だった（最小は種 3 の `short_hands=93`）。
- `end_turn` の証明は、入った項目を `new.get(joined)` で読む。容量を 3 にする植えは、添字の範囲外ではなく、名のある契約 `an earned turn joins the end, the Outpost turn first` で落ちる（下の植え）。
- Kani の2つの assert の文は、読みの質問を名指す（`(reading of Q-0011)`、`(readings of Q-0017, Q-0018)`）。

### この回の植え

植えは、2回目のレビューが使った植え（1回目の 36 と2回目のエンジンの5つ）と、この回の植え（Caravan の3つ、読みの4つ、記録だけを足す1つ）を、632d0fb の写しに1つずつ入れ、探索の縮めた実行（通れば全部の範囲）、照合の 40 局と 20,000 局、`natural::tests` の Throne Room の4つのテストを release で動かした（未追跡の `scratch/tools/plants3.py`。読みの植えは `scratch/tools/plants3.py` の中にある）。照合の数は `both agents` の行の `wrong=` である。2d7ce81 で小さい実行のガードを減らしたが、照合の 40 局が違いなしに（`wrong=0` で）落ちた植えは、Possession を王国から外す植えだけで、それが頼る `possessed_turns` のガードは残した。

この回の植え:

| 植え | 書き換えた所 | 探索（縮めた） | 照合 40 局 | 照合 20,000 局 | 最初の例（照合、印字のまま、前のターンを略す） |
|---|---|---|---|---|---|
| 相手のターンの後の普通のターンで、`auto_single` を切った時だけ Caravan の引きを失う（レビューの植え） | `start_turn` の保留効果を残す条件 | P4 で落ちる（44） | 落ちる（80） | 落ちる（40588） | `... P0's normal turn (turn 105) plays Caravan; P1's normal turn (turn 106) plays no Outpost, Possession or Caravan; then at the first decision of P0's normal turn (turn 107) P0's hand is 5 cards with 37 in its deck and 6 in its discard pile, where it held 5 (when the turn began) and was owed 1 Caravan draws` |
| Possession のターンの次のターンだけ Caravan の引きを失う | 同じ所 | P4 で落ちる（1124、1736） | 落ちる（2） | 落ちる（488） | `... P0's possessed turn (P1 decides) (turn 53) plays Caravan; then at the first decision of P0's normal turn (turn 54) P0's hand is 5 cards ...` |
| Caravan の次のターンの引きを2枚にする | `caravan.rs` の `NextTurn::resume` | P4 で落ちる（2196、3694） | 落ちる（165） | 落ちる（73920） | `... then at the first decision of P0's normal turn (turn 107) P0's hand is 7 cards ...` |
| ターンの始めの窓を相手のものにする（引きが違うプレイヤーのターンに起きる） | `start_turn` の窓 | P4 と P5 で落ちる | 落ちる（252） | 落ちる（114573） | `... P1's normal turn (turn 56) plays Caravan; then P1's hand is 6 cards with 18 in its deck and 6 in its discard pile, where the documents draw 5` |
| Throne Room の連なりを不動点までたどって残す（直接 Duration を使っていない外側も残す） | `zones.rs` の `Zones::staying` | P5 で落ちる（960、1524） | 通る | 落ちる（28） | Throne Room のテスト4つが全部落ちる。レビューの場合は `left: ([1, 1, 1], [1, 1, 2])`、`right: ([1, 1, 1], [1, 1, 1])`（左がエンジン） |
| どの札を使った Throne Room も残す | `Zones::staying` | P5 で落ちる（2220、4785） | 落ちる（34） | 落ちる（21074） | 同じく4つが落ち、レビューの場合は同じ印字 |

レビューの偽の違いを、レビューと同じ形の変更（Clean-up の捨て札が 15 枚以上なら、Outpost の後も5枚引く）で、前の HEAD（07d593b）とこの HEAD の写しに入れ、照合の全部の実行で比べた（未追跡の `scratch/tools/rev15.py`）。前の HEAD は `the hand` のほかに `what stays in play (1): game 17585 (Greedy, auto_single false) ... P1's normal turn (turn 57) plays Outpost 2 times, Caravan 2 times; then before P1's Outpost turn P1 has in play Outpost, Caravan, Throne Room [1, 1, 1] of 3 cards, the documents [1, 1, 2]` を出した。この HEAD は同じ対局（どちらも `boundaries=3904044`）で `the hand` と `the hand at a turn's start` だけを出し、`what stays in play` は出さなかった。

読みの植えは上の「未決の質問の読み」の表にある。

前の植えの結果は、Caravan の引きを失う3つを除いて、レビューの表と同じだった（落ちるか通るか、落ちた時の `wrong=` と違反の数）。その3つは、今の比べで強く落ちる。

- 相手のターンの後の普通のターンで、`auto_single` を切った時だけ引きを失う植え: 前はどの確かめも通った。今は探索の縮めた実行（44）と照合の両方の大きさが落とす（上の表）。
- 同じで `auto_single` を問わない植え: 前は探索だけが落とした。今は照合も 40 局で 151、20,000 局で 75450 を出す。
- 普通のターンで引きを失う植え: 前は照合の 20,000 局だけが落とした（448）。今は 40 局で 151、20,000 局で 75759 を出す。

照合をどちらの大きさでも通る植えは9つである。探索が落とすもの: 列の容量 2、Possession の制限を外す、A1 を外す、行わなかったターンを行ったと数える、`dropped` を数えず容量 2、`return_first` を普通のターンだけにする。Kani だけが落とすもの: 制限が番号を読まない。どれも落とさないもの: 容量 3 と `dropped` を数えない植え（範囲の中で振る舞いを変えない。容量 3 は Kani の `k_capacity_three` が落とす）。

Kani の植え（2回目のレビューの `kani_plants2.py` の 11 を、この HEAD の写しに向けた未追跡の `scratch/tools/kani_plants3.py`）は、どれも1つの証明で `VERIFICATION:- FAILED` になった。容量を 3 にする植えは、前は証明の中の添字で落ちたが、今は `Failed Checks: "an earned turn joins the end, the Outpost turn first"` で落ちる。番号を読まない制限は `a turn left untaken that was allowed (readings of Q-0017, Q-0018)`、相手の待つターンを先に探す植えは `the other player's turn before the previous player's (reading of Q-0011)` で落ちた。

### この回の数

HEAD 2d7ce81 で、`cargo clean` の後に次を動かした（数は1回の実行の出力。16 コアの Apple M4 Max を他の作業と分け合い、時間は参考の値）。

- `RUSTFLAGS="-D warnings" cargo check --locked --all-targets` と `cargo fmt --check` はどちらも終了コード 0。`cargo test --locked -- --nocapture` は `test result: ok. 392 passed; 0 failed; 4 ignored; ... finished in 80.86s` を出した（388 に Throne Room のテスト 4 つを足した数）。`./check_mutations.sh` は `mutations: 34 of 34 rejected for the stated reason` と `unit tests: 392 passed` を出した。
- スキルのコマンドは `test result: ok. 10 passed; ... finished in 29.87s`、`/usr/bin/time -p` は `real 39.11`（release のビルドを含む）を出した。前後の load average は `{ 9.04 19.89 18.02 }` と `{ 7.63 18.15 17.47 }`。
  - 探索の鍵の行は、全部の範囲、縮めた実行、レビュー A の鍵、鍵の成分を外した実行のどれも 7022ef0 の時と同じ（`keys=20 witnesses=1280 transitions=163840 ... key_mismatches=0`、`keys=20 witnesses=1208 transitions=231936 ... key_mismatches=0`、`reviewer key: keys=433 ... transitions=41568`、外した実行の `key_mismatches` は 8392/10392、6500/7616、80/69、1715/3492、20640/21616）。
  - 性質ごとの `checked` は、P4 だけが変わった。切った時 1561472 から 1609600、入れた時 1287545 から 1384729。ターンの始めの手札の比べが加わり、次のターンが自分のものの時の Clean-up の手札の比べがそこに移ったためである。ほかの性質の `checked` と、全部の `violations=0` は同じ。
  - 照合の全部の実行は `natural full both agents: games=40000 capped=0 boundaries=3915164 jumps=0 outpost_turns=66864 possessed_turns=11283 lapsed=3091 ends=40000 ends_with_turns_waiting=963 ties=2200 wrong=0 seconds=29.9`、`hands=3837819 short_hands=166 start_hands=3875140 owed_draws=76162 owed_after_another_turn=73631 start_hands_unseen=24 in_play=3875164 thrones_unseen=1242 decisions=18145995 possessed_decisions=53455`、`max_turn=202 max_discard=94 min_deck=0` を出した。対局の数え（1行目）は前と同じ。`hands` が 3915164 から減ったのは、次のターンが自分のものの時の手札を `start_hands` で比べるようにしたためで、`short_hands` が 158 から 166 に増えたのは、ターンの始めの比べでも足りなかった手札を数えるためである。
- `cargo kani` は `Complete - 2 successfully verified harnesses, 0 failures, 2 total.` を出した。`take_hands_out_only_what_the_limits_allow` は `** 0 of 560 failed (4 unreachable)` と `Verification Time: 43.957367s`、`end_turn_keeps_every_turn_earned_or_counts_it_dropped` は `** 0 of 317 failed (1 unreachable)` と `Verification Time: 9.267269s`（確かめの数が 286 から 317 に増えたのは、`get` で読むようにしたため）、`real 60.53`、後の load average は `{ 6.42 15.93 16.68 }`。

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
- 照合は、1ターンに何を使ったかを決定の流れから数える。`auto_single` を入れた対局で Throne Room が Throne Room を使った境目（`thrones_unseen=1242`）では、Throne Room の枚数を比べていない。決定を返さないターンを挟んだ境目では、手札と場を比べていない（PR の種の全部の実行では 0 回、種 4 と 5 では `jumps=2`）。ターンの始めの手札は、他のプレイヤーの Action のフェイズの決定から1回の `step` で始まったターンでは比べていない（`start_hands_unseen`、PR の種の全部の実行で 24）。その `step` の中で、相手の攻撃などで見えないまま手札が変わりうるからである。
- 探索では、ターンの始めの手札を、節点の写しで始めの選択に答えて見る。決定を返さないターン（`auto_single` を入れた時）の始めの引きは、そのターンの Clean-up で手札ごと捨てられるので、見えない。
- Kani の証明は、列の2つの関数だけについてである。入力の列は 4 項目まで（容量）、`dropped` は 254 未満から始める（255 で止まる数え方なので）。どのターンを文書が待たせるか、カードの使用、Clean-up、A1、終わりは言わない。CI は Kani を動かさない。

## 次の対象の候補

観測（`observe.rs`）が、Possession のターンの間に操る人へ見せる札と見せない札。今は二つの世界の検査が見る側ごとに標本で確かめている。同じ明示的な状態探索で、Possession のターンの全部の遷移について、見る側の観測が等しい2つの世界を作って比べられる。新しい道具は要らない。
