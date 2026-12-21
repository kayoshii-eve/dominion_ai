# 形式的な検証: 追加ターンのあるターンの並び（M1）

エンジンが追加ターン（Outpost のターンと Possession のターン）を含むターンの並びを、文書の決まりどおりに進めるかを、3つの確かめで調べた。1つ目は、決めた範囲の遊び方の順を全部たどる探索で、各状態を手で置いてから動かす（下の「手で置いたもの」と「鍵」）。2つ目は、誰も手で置かない自然な対局の照合で、同じ文書の決まり（`Spec`）とターンの境目ごとに比べる（下の「自然な対局との照合」）。3つ目は、待つ追加ターンの列の関数を、たどり着けない列も含めて Kani で証明するもの（下の「Kani による列の証明」）。どれも1つでは足りず、互いの穴を埋める。検証は本物のエンジンの状態を動かして行い、手で作った型はエンジンの横に置かない。コードは `engine/src/verify_turns.rs`、`engine/src/verify_natural.rs`、`engine/src/turn.rs` の末尾の `#[cfg(kani)] mod proofs`、次に変える作業者が読む手順は `.claude/skills/verify-turn-sequence/SKILL.md` にある。ルールの出典は [docs/rules/turn-structure.md](../rules/turn-structure.md) の手順 1、2.3、10、11 と A1、[docs/rules/cards/seaside.md](../rules/cards/seaside.md)、[docs/rules/cards/alchemy.md](../rules/cards/alchemy.md)、[docs/rules/cards/adventures.md](../rules/cards/adventures.md)（Ratcatcher）、[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0011、Q-0016、Q-0017、Q-0018、Q-0023 である。数の節の数は、書き添えたコマンドの1回の実行の出力で、測った commit を添える。

## 道具と、それが答えること

問いは「どの順でカードを使っても、エンジンは規則が許すターンを取るか」である。状態は小さく、順は多い。問いはコードそのものについてで、状態も小さいので、本物のエンジンの状態を全部たどる明示的な状態探索を選んだ。Kani（0.68.0）は、列の関数を、たどり着けない列も含めて全部の入力で確かめる部分に使う（下の「Kani による列の証明」）。

- 1つの節点は、あるターンが最初に返した決定で止まった本物の `State` である。
- 1つの遷移は、その節点から1ターンを本物のカードの使用で進め、`State::step` を、後のターンが決定を返すかゲームが終わるまで呼ぶ。
- 状態は鍵（下の「鍵」）で合わせ、新しい鍵が出なくなるまでたどる。深さの上限はない。たどり着く鍵の集まりが閉じるので、範囲の中のどれだけ長い遊び方にも性質が成り立つと言える。ただしそれは、確かめるコードが、鍵と、証人が変える部分の外を読まない時に限る（下の「鍵」の「通った時に言えること」）。
- 各遷移で8つの性質を確かめる。比べる相手は、文書から書いた次のターンの決まり（`Spec`）と、性質の文そのものである。`Spec` は `ExtraTurns` を写したものではない。手札の枚数、Caravan が次のターンに引く枚数、場に残る札、同点の決まり、操られたターンで答える人も `Spec` に書き、探索と自然な対局の照合が同じものを使う。未決の質問の読みを変える時に書き換える所は、下の「未決の質問の読み」の表にある。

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

エンジンに足したテストだけの書き込みは `Zones::set_supply` の1つである。

## 性質

各性質を1文で、壊れた時の害と、それを保つコードとともに書く。「確かめた数」は下の「数」の節にある。

1. 追加ターンを1つも落とさず、列は文書が待たせるターンだけをちょうど持つ。害: 規則が与える追加ターンを失うか、与えないターンを得る。コード: `turn.rs` の `ExtraTurns`、`ExtraTurns::end_turn`、`ExtraTurns::take`、`ThisTurn`、`run_step` の `Step::ExtraTurn`、`cards/alchemy/possession.rs` の `play`。確かめ方: 各遷移で `ExtraTurns::dropped` が 0 で、列の中身が文書の待つターンと等しい。列がいちばん長くなった時の長さも測る（`Measure::queue`）。探索が示すのは、落ちるターンがないことと、範囲の中で列がいちばん長くて 3 であることである。容量が 3 でもこの確かめは通るので、容量 4 そのものは確かめていない。容量 4 を超えないことと、入りきらないターンを `dropped` がちょうど数えることは、Kani の証明が示す（下）。
2. Possession のターンはそのプレイヤーの2回続けての追加ターンにならず、Outpost のターンはそのプレイヤーの3回続けてのターンにならない（Q-0017 の選択肢 A、ターンが行われる順で数える）。害: エラッタが許さないターンを得る。コード: `ExtraTurns::take`、`previous_was_mine`、`start_turn`。確かめ方: 実際に行われたターンの並びで、各ターンを直前の2つと比べる。
3. 次のターンは文書の決まりが名指すものである。直前のターンのプレイヤーの待つターンが先、次に相手の待つターン、なければ通常の順。1人に複数待つ時はその人がどの順を選んでもよいとして、次のターンについては選べる順を全部比べる。その先は、エンジンが残した列だけをたどる（選ばなかった順の残りはたどらない）。害: 違うプレイヤーが動く。コード: `ExtraTurns::take`、`start_turn`（通常のターンのプレイヤーを `Tokens::normal_turns` で選ぶ）、`end_turn`、`possession.rs` の `play`。選ぶ順がその後のターンも変えないことは、この探索では示していない。文書の決まりだけを写した型（リポジトリにない。再現するコマンドはない）では、選ぶ順で残りの列が変わる場合があっても、その後に行うターンはどの順でも同じだった。
4. Clean-up は、Outpost を使ったターンなら3枚、ほかは5枚を引き、山札と捨て札を合わせてそれより少なければ、あるだけを引く。Possession のターンで脇に置いた札は、その Clean-up ではまだ戻っておらず、引かれない。Clean-up の後で捨て札に戻る（`Spec::drawn`）。Caravan を1回使うごとに、持ち主の次のターン（種類を問わず、間に誰のターンがあっても）の始めに、山札と捨て札に札がある限り1枚多く引く。戻った札も引ける。そのターンの始めの窓で Ratcatcher を1枚呼び出すごとに、手札に札があれば1枚を廃棄する。呼び出しと引きの順はプレイヤーが選び、どの順でも同じ式で数える（`Spec::start_hand`）。ゲームの最初の決定では、両方のプレイヤーが準備で引いた5枚を持つ（`Spec::FIRST_HAND`）。Possession のターンの決定は全部、操る人が答える。害: 手札の枚数が違う。操られた人が自分のターンを決める。コード: `cards/seaside/outpost.rs` の `play`、`cards/seaside/caravan.rs` の `play` と `NextTurn::resume`、`cards/adventures/ratcatcher.rs` の `call` と `TrashOne`、`cleanup_discard`、`Step::CleanupDraw`、`start_turn`（`Turn::controller`、残す保留効果、ターンの始めの窓）、`end_turn`、`Window`、`fire` と `call`（窓が酒場の札を呼び出す所）、`frame.rs` の `State::actor`。獲得が操る人に行くことは、範囲のカードが獲得しないので確かめていない。Ratcatcher は探索の範囲になく、照合だけが確かめる。確かめ方は、比べるものごとに次のとおり。どれも等しいかを比べ、「少なくてもよい」という許しは置かない。山札と捨て札の枚数は、比べるその時に読んだ手札、山札、捨て札、脇に置いた札の枚数の和から出す。引くことはこの4つの間で札を動かすだけである。ターンの始めの手札を比べる時は、その和から、ターンが始まった後に脇に置いた札を引き、呼び出しが廃棄した札を足して、ターンが始まった時の和に戻す（窓が閉じる前に札を脇に置くのは、Possession のターンの呼び出しの廃棄だけである）。
   - Clean-up の手札（`Spec::drawn`）: 次のターンが他のプレイヤーのものなら、次の決定で比べる。探索と照合の両方。
   - 次のターンの手札: そのターンの始めの窓を過ぎた最初の決定で（Caravan の引きと Ratcatcher の呼び出しはそこまでに済む）、ターンが始まった時に持っていた枚数、自分の使った記録から数えた引く枚数（`Spec::owed`）、照合が見た呼び出しの廃棄の数（`Spec::trashes`。呼び出しの時に手札に札があったものだけ）から `Spec::start_hand` が出す枚数と比べる。エンジンの保留効果は読まない。持っていた枚数は、前のターンが自分のものならその Clean-up の手札（`Spec::drawn`、脇に置いた札の数とともに）である。そうでなければ、探索では、その遷移で手で置いた後の手札（引く枚数は節点の `owed` が運ぶ）、照合では、ターンが始まる前の最後の決定での手札である。探索では、ターンの始めの選択で止まった節点の写しに Village を1枚手札に入れてから（数えない）始めの選択に答え、`auto_single` を入れた時もターンが Action の決定で止まるようにする。
   - 照合が比べずに数える手札は3つある。他のプレイヤーの Start か Action のフェイズの決定から1回の `step` でターンが始まった時（その `step` の中で、見えないまま手札が変わりうる。`start_hands_unseen`）、決定を返さないターンの後（同じ数え）、Start か Action のフェイズの決定からの `step` で終わった Possession のターンの後（その `step` が、照合が最後に数えた後で札を脇に置いたかもしれず、脇に置いた枚数が分からない。`set_aside_unseen`。Treasure や Buy のフェイズの決定からの `step` で終わった時は、照合の対局の札は何も脇に置かないので、読んだ枚数で足りる）。手札が5枚か3枚と Caravan の引きから外れる場合ごとのテストと植えは、下の「手札が外れる場合の表」にある。
   - 答える人: 探索と照合の両方。
5. 各 Clean-up の後、ターンのプレイヤーの場には文書が残すと言う札だけがある。Outpost はそのターンが次に来る時だけ、Caravan は全部、Throne Room は、残る Duration を少なくとも1枚直接使ったものが1枚ずつ（ほかに何を使っても1枚。Throne Room だけを使い、その Throne Room が Duration を使った時は残らない）。害: 札が山札の巡りから外れる、または早く戻る。コード: `zones.rs` の `Zones::staying` と Clean-up の移動、`outpost.rs` の `play`、`cards/seaside/caravan.rs` の `play`、`cards/dominion/throne_room.rs` の `Choose::resume`、`run_step` の `Step::Play`（`keeps`）、`start_turn`、`end_turn`。 照合は、呼び出した Royal Carriage が、使い直した札が残る間だけ残ることも比べる（`Spec::in_play_after`、`Carriage`）。Duration を使った Throne Room を Royal Carriage が使い直す場合は、Q-0026（未回答）の読みに立つ。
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

このどれかを読む変更は、探索では性質を破っても通りうる。たとえば、Possession のターンをターン 12 の後は行わない変更、捨て札が 20 枚以上なら Outpost のターンを行わない変更、Outpost の3枚を混ぜ直さずに引く変更は、探索の2つのテストを通り、自然な対局の照合だけが落とす（下の「照合が落とす植え」）。

そういう変更をする時の決め方は、スキルの「Does my change touch it?」に書いた。手で置かない部分（新しいトークン、`Turn` や `ExtraTurns` の新しい欄、脇に置いた札）なら、`Key` と `COMPONENTS`（外す植えも足す）か `shade` に入れて、探索で確かめる。手で置く部分（手札、山札、捨て札、Action、Supply）とターンの番号なら、探索では変えられないので、自然な対局の照合の全部の実行に頼り、その出力で対局がその場合に届いたことを見る。届かなければ、`selfcheck::kit::Game` で場合を組む単体テストを足す。

## 自然な対局との照合

`engine/src/verify_natural.rs`（`verify_turns` の子のモジュール `natural`、テストだけ）は、手で置かない対局でエンジンを同じ `Spec` と比べる。

- 対局: 自己検査（`selfcheck`）の王国のカード（`KINGDOM_CARDS`、33 種）から 10 種を選ぶ。対局の番号を 4 で割った余りで、Outpost と Possession の両方、Outpost だけ、Possession だけを入れ、余りが 3 の時はどちらも入れない。残りは等しい確からしさで選ぶ。手は自己検査の `Uniform` と `Greedy` が選び、`auto_single` は対局ごとに入れる時と切る時を交互にする。1,000 ターンを超えた対局は打ち切って `capped` に数える。
- ターンの境目ごとに比べること: 次のターンと待つターン（`Spec::next`。1回の `step` が2ターン始めたら、間のターンも開く。待つターンは並びを問わずに比べる）、終わったターンのプレイヤーの手札（次のターンが他のプレイヤーのものなら、次の決定で `Spec::drawn` と比べる）、次のターンのプレイヤーの手札（そのターンの始めの窓を過ぎた最初の決定で、上の性質 4 のとおりに比べる）、場に残る札（`Spec::in_play_after`。ほかの札が残っていないことも見る。呼び出した Royal Carriage は、使い直した札が残る間だけ残る。`Resolving` から使い直した札が分からない呼び出しは `calls_unseen` に数え、その後は比べない）、ゲームの終わり（条件を満たしたターンで終わり、その前の境目では満たしていない）、同点の決まり（`Spec::winner`）、各決定に答える人（`Spec::actor`）。1回の `step` が始めたターンが 3 以上でも落とす。違いの反例の各ターンには番号が付く（`P0's normal turn (turn 23) plays ...`）。
- 1ターンに何を使ったかは、決定の流れから数える（行動フェイズで使う札、Throne Room が選ぶ札、Vassal が使う札）。Throne Room で Throne Room を使い、`auto_single` を入れた時は、強制された選択が返らないので、どの Throne Room が何を使ったか分からない。その境目では Throne Room の枚数を比べない（`thrones_unseen`）。
- 数え: 対局、境目、Outpost のターン、Possession のターン、行われずに消えたターン（`lapsed`）、終わり、ターンが待ったままの終わり、同点、Clean-up の手札（`hands`）、足りなかった手札、ターンの始めの手札（`start_hands`）、そのうち引く枚数が 1 以上のもの（`owed_draws`）とその中で間に他のプレイヤーのターンがあったもの（`owed_after_another_turn`）、比べなかったターンの始め（`start_hands_unseen`）、場、決定、Possession のターンの決定。3行目に、境目で見た最も遅いターン（`max_turn`）、最も多い捨て札（`max_discard`）、最も少ない山札（`min_deck`）を出す。違いは種類ごとに数、その種類が破る性質、その性質の文が立つ未決の質問、最初の例を出す。4行目に、下の「手札が外れる場合の表」の場合ごとに、出会った数（と `start_trashes`、`carriages_staying`、`carriage_calls`、`calls_unseen`）を出す。ゲームの最初の決定では、両方の手札が5枚かも比べる。テストは、違いが1つでもあれば落ちる。どれかが 0 なら落ちる数（ガード）は、下の「ガード」に書く。
- 種: `NATURAL_SEED`（10進か `0x` の16進。既定は `0x7475726e`）で対局の種を変えられ、全部の実行では `NATURAL_GAMES` で手ごとの対局の数も変えられる。違いを探す時に使う。全部の実行に `NATURAL_BIAS=1` を付けると、手札が足りなくなる場合に偏らせた対局になる（下の「偏らせた探し」）。`NATURAL_POOL=<n>` を付けると、`KINGDOM_CARDS` の先頭 n 種（29 から 33）から王国を選ぶ。29 は Ratcatcher を入れる前の組である。`selfcheck::pool` は 34（Way of the Mouse を足した組）と 35（さらに Inheritance を足した組）も返すが、照合の対局は組の札を全部王国の山として置くので、`NATURAL_POOL=34` と `35` は対局の前に `the self-check's cards: NotAKingdomPile(CardId(550))` で落ちる。照合の数は 33 種の組でだけ測れる。

大きさは2つ。ふつうの `cargo test`（CI も）が動かす `the_turn_sequence_holds_in_natural_games` は、手ごとに 40 局である。スキルのコマンドが動かす `the_turn_sequence_holds_in_many_natural_games`（`#[ignore]`）は、手ごとに 20,000 局である。数は下の「数」の節にある。

届かないこと: 3つ待つ列（列の容量を 2 にする植えが 20,000 局の照合を通る。下の「植えた誤り」）は、自然な対局ではほとんど起きない。決定を1つも返さないターンには、33 種の組の全部の実行が出会う（`jumps` は、1回の `step` が2つのターンを始めた境目の数で、40,000 局で 552）。ただし、そこで比べるのは次のターンと待つ列で、手札と場は比べない（`start_hands_unseen`）。3つ待つ列と、決定を返さないターンの後の手札と場は、探索が受け持つ。逆に探索は、上の「通った時に言えること」の部分を変えない。どちらも完全ではなく、互いの穴を埋める。対局が出会わない遊び方（たとえば、ある順の使い方）は、どちらでも確かめていないことがある。

### Throne Room の連なりの数え

`Played` は、使った Throne Room を1枚ずつ、直接使った札のうち場に残りうるもの（そのターンの最初の Outpost、Caravan）とともに持つ（`Throne`）。`Spec::in_play_after` は、残る Duration を少なくとも1枚直接使った Throne Room を、1枚につき1回数える。Throne Room で Throne Room を使い、内側の Throne Room が最初の Outpost と Caravan を使っても、その Throne Room は 1 枚と数える（エンジンと seaside.md も 1 枚）。1枚の Throne Room が最初の Outpost を2度選ぶことはない。Throne Room は使うたびに手札から札を選び、最初の Outpost は選ばれた時に場に出るので、2度目に選べる Outpost は別の札で、それは残らない。

この場合と隣の場合を、手で組んだ対局で、照合と同じく決定から `Played` を読んで確かめるテストがある（`natural::tests`、`auto_single` は切る）。どれも、次は P0 の Outpost のターンである。

| テスト | 使う順 | 文書（Outpost、Caravan、Throne Room） | エンジン |
|---|---|---|---|
| `an_inner_throne_room_on_the_first_outpost_and_a_caravan_stays_once` | Throne Room、Throne Room、Outpost、Caravan | `[1, 1, 1]` | `[1, 1, 1]` |
| `an_inner_throne_room_on_a_second_outpost_and_a_caravan_stays_for_the_caravan` | Village、Outpost、Throne Room、Throne Room、Outpost、Caravan | `[1, 1, 1]` | `[1, 1, 1]` |
| `an_inner_throne_room_on_two_outposts_stays_once` | Throne Room、Throne Room、Outpost、Outpost | `[1, 0, 1]` | `[1, 0, 1]` |
| `two_inner_throne_rooms_each_on_one_duration_card_both_stay` | Throne Room、Throne Room、Outpost、Throne Room、Caravan、Village | `[1, 1, 2]` | `[1, 1, 2]` |

### 未決の質問の読み

未決の質問の読みを、写しで1つずつ反対の選択肢に変えると、次のものが落ちる（下の植えの表と同じ実行）。

| 質問と変えた読み | 書き換えた所 | 落ちたもの（縮めた探索、照合 40 局 / 20,000 局） |
|---|---|---|
| Q-0011 の、列全部を予約された順に取る読み（今の読みは wiki のページの決まり） | 1 か所: `Spec::next` の `first` を `pool` の先頭だけにする | P1 が切った時 576、入れた時 576、P3 が入れた時 576。照合は 40 局で通り、20,000 局で `the turns left waiting` 1 |
| Q-0016 の B（Outpost は自分のターンの Clean-up で捨てる） | 1 か所: `Spec::in_play_after` の `outpost` | P5 が 864 と 864。`what stays in play` 141 / 66864 |
| Q-0017 の B（そのプレイヤー自身のターンの並びで数える） | 4 か所、どれも `Spec` の中: 欄 `last: [u8; 2]`、`Spec::start` の初めの値、`Spec::then` の更新、`Spec::allowed` の `P => self.last[t.0 as usize] == N` | P2 が 216 と 864、P3 が 216 と 1080。`the next turn` 1 / 413 |
| Q-0018 の B（操られたターンの直後の Outpost のターンは行わない） | 1 か所: `Spec::allowed` の `O` の行 | P2 が 864 と 864、P3 が 864 と 1728。`the next turn` 1 / 449 |

Q-0011 を1か所にするため、`Spec` は待つターンを予約された順のまま持ち、エンジンの列と比べる時は両方を並べ替える（`sorted`）。P2 も `Spec::allowed` で判定するので、Q-0017 と Q-0018 を変えると P2 も落ちる。Q-0017 は1か所にできない。各プレイヤーの最後のターンの記録は、今の読み（A）では文書の状態に入らないので、それを `Spec` に置くと、鍵が正しく合わせる証人どうしで `Spec` が違ってしまう。記録だけを足した写し（読みは A のまま）では、全部の範囲の探索が `key_mismatches=10695` と `9101`（文書の状態の違い）で落ちる。B にする時はエンジンにも同じ記録が要り、それを `Key` にも入れることになる。

違いの行は、その違いが破る性質と、その性質の文が立つ未決の質問を名指す。探索は `counterexample (Q-0011 (Spec::next), Q-0017 and Q-0018 (Spec::allowed)): ...` の形、照合は `the next turn (413; P3, Q-0011 (Spec::next), Q-0017 and Q-0018 (Spec::allowed)): ...` の形である（`READINGS` と照合の `KINDS`）。読みに立たない性質（P4、P6、P7、P8）は `no open question` と出す。 P5 は Q-0016 と Q-0026（`Spec::in_play_after`）を名指す。

### 手札の比べ

照合は、文書が与える枚数を `Spec`（`drawn`、`start_hand`、`FIRST_HAND`）に書き、等しいかを比べる。「少なくてもよい」という許しは置かない。ゲームの最初の決定では、両方のプレイヤーが5枚を持つ（Dominion2nd の PDF 4 ページ目）。

照合が読むもの: 山札と捨て札の枚数は、比べる時に読んだそのプレイヤーの手札、山札、捨て札、脇に置いた札の枚数の和（`cards`）から出す。Clean-up の後の引きは、この4つの間で札を動かすだけである。ターンの始めの窓で Ratcatcher が廃棄した札はこの和から出ていき、Possession のターンなら脇に置いた札として和に残る。そこでターンの始めの手札を比べる時は、和から、比べる時に読んだ脇に置いた札の枚数を引き、廃棄した枚数を足して、ターンが始まった時の和に戻す。窓が閉じる前に札を脇に置くのは呼び出しの廃棄だけで、前の Possession のターンが脇に置いた札はそのターンの後に全部戻るので、窓が開いた時に脇に置いた札はない（alchemy.md、Possession と `end_turn`）。Clean-up の手札は `Spec::drawn(その和, 脇に置いた枚数)`、ターンの始めの手札は `Spec::start_hand(持っていた枚数, 引く枚数, 廃棄した枚数, その和)` である。脇に置いた枚数は、Possession のターンの各決定の前に照合が読んだ `Loc::PossessedTrash` の最大である。引く枚数と廃棄した枚数は照合自身の記録から数える。探索も同じ2つの式で比べる（探索の範囲では山札が足りなくならず、脇に置く札も Ratcatcher もないので、式は5枚か3枚と Caravan の引きの和を出す）。

### 手札が外れる場合の表

各場合のテストは `natural::tests` にあり、照合の `Game::run` を、`selfcheck::kit::Game` で組んだ対局と決めた選択（`scripted`）で動かす。照合と同じ比べで違いが 0 で、その場合に届いた数え（4行目）が正しいことを確かめる。植えは、エンジンの写しに1か所ずつ入れて、`natural::tests::`（組んだテストと 40 局の照合）を release で動かした（下の「手札の植え」）。

植えの名前は、下の「手札の植え」の表と同じである。印字は、植えの写しでそのテストだけを1スレッドで動かした出力の、照合の違いの行である（未追跡のスクリプトで取った）。

| 場合 | テスト | 植え | 照合の印字（植えた写しで、略さず） |
|---|---|---|---|
| Clean-up で山札と捨て札が足りない（次は他のプレイヤー） | `a_short_clean_up_draws_what_deck_and_discard_pile_hold` | `n_clean_up_draw_without_a_shuffle`（Clean-up の引きが捨て札を混ぜない） | `the hand (1; P4, no open question): ... then P0's hand is 0 cards with 0 in its deck, 3 in its discard pile and 0 set aside, where the documents draw 3 (5 or what deck and discard pile hold, 0 cards set aside not yet back)` |
| Outpost の3枚を足りない山札から | `outpost_s_three_with_a_short_deck` | `r_outpost_hand_drawn_without_a_shuffle`（Outpost の3枚を、捨て札を混ぜずに引く） | `the hand at a turn's start (1; P4, no open question): ... then at the first decision of P0's Outpost turn (turn 2) P0's hand is 0 cards with 0 in its deck, 2 in its discard pile and 0 set aside, where it held 2 (drawn in its Clean-up) and was owed 0 Caravan draws, so the documents give 2` |
| Caravan の引きで山札が尽きている（捨て札を混ぜて引く） | `a_caravan_draw_shuffles_the_discard_pile_when_the_deck_is_empty` | `n_caravan_draw_without_a_shuffle`（Caravan の引きが山札にある時だけ引く） | `... then at the first decision of P0's normal turn (turn 3) P0's hand is 5 cards with 0 in its deck, 5 in its discard pile and 0 set aside, where it held 5 (when the turn began) and was owed 1 Caravan draws, so the documents give 6` |
| 2枚の Caravan と Caravan への Throne Room で3枚引くが、残りは1枚（山札も捨て札も空になる） | `three_caravan_draws_with_one_card_left_draw_one` | `n_caravan_draw_without_a_shuffle`（残る1枚は P1 の Witch の Curse で、捨て札にある） | `... P0's normal turn (turn 1) plays Caravan 3 times; ... P0's hand is 5 cards with 0 in its deck, 1 in its discard pile and 0 set aside, where it held 5 (when the turn began) and was owed 3 Caravan draws, so the documents give 6` |
| 脇に置いた札: Clean-up の前には戻らない | `cards_set_aside_are_not_drawn_in_the_clean_up_of_their_turn` | `n_set_aside_returns_before_the_clean_up_draw`（Clean-up の引きの前に戻す） | `... then at the first decision of P1's normal turn (turn 3) P1's hand is 5 cards with 0 in its deck, 0 in its discard pile and 0 set aside, where it held 2 (drawn in its Clean-up) and was owed 0 Caravan draws, so the documents give 2` |
| 脇に置いた札: Clean-up と Caravan の引きの間に戻る（戻った札を Caravan の引きが引く） | `a_caravan_draw_takes_a_card_set_aside_and_returned_after_a_short_clean_up` | `n_set_aside_returns_before_the_clean_up_draw` | `... P1's hand is 4 cards with 0 in its deck, 0 in its discard pile and 0 set aside, where it held 1 (drawn in its Clean-up) and was owed 1 Caravan draws, so the documents give 2` |
| 同じ対局で、戻った札で山札を作り直した後の Caravan の引き | 同上 | `n_caravan_draw_without_a_shuffle` | `... P1's hand is 1 cards with 0 in its deck, 3 in its discard pile and 0 set aside, where it held 1 (drawn in its Clean-up) and was owed 1 Caravan draws, so the documents give 2` |
| 脇に置いた札: 引きの後まで戻らない | 同上 | `n_set_aside_never_returns`（戻さない） | `... P1's hand is 1 cards with 0 in its deck, 0 in its discard pile and 3 set aside, where it held 1 (drawn in its Clean-up) and was owed 1 Caravan draws, so the documents give 2` |
| Possession のターンで操られた人の Caravan を使う（引くのは操られた人の次のターン） | `a_caravan_played_in_a_possessed_turn_draws_for_the_possessed_player` | `f2_caravan_draw_at_the_wrong_player_s_turn`、`f2_caravan_draw_lost_after_a_possessed_turn` | どちらも `... then at the first decision of P1's normal turn (turn 3) P1's hand is 5 cards with 6 in its deck, 5 in its discard pile and 0 set aside, where it held 5 (drawn in its Clean-up) and was owed 1 Caravan draws, so the documents give 6` |
| ターンの前に攻撃で手札を捨てる（Militia） | `militia_before_the_turn_and_a_caravan_draw_from_the_cards_it_discarded` | `n_caravan_draw_without_a_shuffle` | `... P0's hand is 3 cards with 0 in its deck, 2 in its discard pile and 0 set aside, where it held 3 (when the turn began) and was owed 1 Caravan draws, so the documents give 4` |
| ターンの前に札を山札に戻す（Bureaucrat の相手） | `bureaucrat_s_victim_starts_with_the_card_it_put_back_on_its_deck` | `n_other_player_drawn_back_to_five_at_clean_up`（攻撃した人の Clean-up で相手も5枚まで引く） | `... then at the first decision of P0's normal turn (turn 3) P0's hand is 5 cards with 1 in its deck, 5 in its discard pile and 0 set aside, where it held 4 (when the turn began) and was owed 0 Caravan draws, so the documents give 4` |
| 自分のターンの中で札を山札に戻してから足りない Clean-up（Harbinger、Artisan） | `harbinger_puts_a_card_back_before_a_short_clean_up`、`artisan_puts_a_card_back_before_a_short_clean_up` | `n_clean_up_draw_without_a_shuffle` | `... P0's hand is 1 cards with 0 in its deck, 2 in its discard pile and 0 set aside, where the documents draw 3 ...`、`... P0's hand is 1 cards with 0 in its deck, 1 in its discard pile and 0 set aside, where the documents draw 2 ...` |
| ゲームの最初のターン | `the_turn_sequence_holds_in_natural_games`（対局ごとに最初の決定で両方の手札を比べる） | `n_first_hand_of_four_for_p1`（準備で P1 に4枚だけ配る） | `the hand at a turn's start (40; P4, no open question): game 0 (Uniform, auto_single true): ; then at the first decision of the game P1's hand is 4 cards, where setup draws 5` |
| ターンの始めの窓で呼び出した Ratcatcher が手札の札を廃棄する | `a_ratcatcher_called_at_a_turn_s_start_trashes_a_card_of_the_hand_it_held` | `spec_ignores_the_trash`（`Spec::start_hand` が廃棄を引かない） | `... then at the first decision of P0's normal turn (turn 3) P0's hand is 4 cards with 6 in its deck, 5 in its discard pile and 0 set aside, where it held 5 (when the turn began), was owed 0 Caravan draws and trashed 1 cards for Ratcatchers, so the documents give 5` |
| 空の手札で、Caravan の引きの前に呼び出す（何も廃棄しない。Q-0023） | `a_ratcatcher_called_with_an_empty_hand_before_a_caravan_draw_trashes_nothing` | `o1_oracle_counts_a_trash_from_an_empty_hand`（照合が空の手札での呼び出しも廃棄に数える） | `... then at the first decision of P0's normal turn (turn 3) P0's hand is 1 cards with 0 in its deck, 0 in its discard pile and 0 set aside, where it held 0 (when the turn began), was owed 1 Caravan draws and trashed 1 cards for Ratcatchers, so the documents give 0` |
| Possession のターンで呼び出し、廃棄した札は脇に置かれる。Caravan の引きが足りず、山札と捨て札の枚数で手札が決まる | `a_ratcatcher_called_in_a_possessed_turn_while_a_caravan_draw_comes_up_short` | `o2_oracle_forgets_the_possessed_set_aside`（照合が脇に置いた札を和から引かない）、`spec_ignores_the_trash` | どちらも `... then at the first decision of P1's possessed turn (P0 decides) (turn 4) P1's hand is 2 cards with 0 in its deck, 0 in its discard pile and 1 set aside, where it held 3 (when the turn began), was owed 1 Caravan draws and trashed 1 cards for Ratcatchers, so the documents give 3` |
| 手札を変える Reaction | なし | なし | 起こらない。33 種の Reaction は Moat だけで、Moat は見せるだけで手札を離れない。Moat が攻撃を防いだ時の手札は、照合が最後の決定で読む。 |
| 他のプレイヤーの Start か Action のフェイズからの `step` で始まったターン（Council Room の引き、自動で答えた攻撃） | `a_turn_begun_from_the_other_player_s_action_phase_is_counted_unseen` | 比べない（`start_hands_unseen`） | 見えないまま手札が変わりうるので比べず、数える。この所の植え `c3_draw_lost_when_the_step_left_another_player_s_action_phase` は照合を通り、探索が P4 で落とす。 |
| 決定を返さないターンの後 | `the_hands_after_a_silent_turn_are_counted_unseen` | 比べない（`start_hands_unseen`） | 間のターンの Clean-up が見えないので比べず、数える。`c3_draw_lost_after_a_silent_turn` は照合を通り、探索が P4 で落とす。 |
| 最後の `step` で札を脇に置いたかもしれない Possession のターンの後 | `a_possessed_turn_that_sets_cards_aside_in_its_last_step_is_counted_unseen` | 比べない（`set_aside_unseen`） | 脇に置いた枚数が分からないので比べず、数える。偏らせない全部の実行では 218 回、偏らせた実行では 1,011 から 1,168 回。 |

植えのうち、同じ場合の別のテストで印字が出なかったもの: `n_other_player_drawn_back_to_five_at_clean_up` は Militia のテストを通る（P0 の山札が空で、植えの引きは混ぜ直さないので何も引かない）。Bureaucrat のテストと、照合の 40 局（`wrong=273`）と 20,000 局（`wrong=135462`）が落とす。`n_set_aside_never_returns` は、Caravan のない `cards_set_aside_are_not_drawn_in_the_clean_up_of_their_turn` では違いを出さない（その対局では、戻るはずの札を引く手順がない）。そのテストは数えの確かめ（`set_aside_returns` などが `(2, 2, 3)` で、期待の `(1, 1, 3)` でない）で落ちる。違いの行は、戻った札を引く対局のテストが出す。

Ratcatcher の3行の植えは、作業木の `engine/` に1つずつ入れて `cargo test --locked --lib -- ratcatcher natural::tests` を動かし、終わるたびにファイルを元に戻して確かめた（未追跡のスクリプト）。`spec_ignores_the_trash` は1行目と3行目のテストと 40 局の照合を落とし、廃棄のない2行目は通る。`o1_oracle_counts_a_trash_from_an_empty_hand` は2行目のテストだけを落とす。`o2_oracle_forgets_the_possessed_set_aside` は3行目のテストだけを落とす。o2 は、Possession のターンに呼び出しが廃棄し、しかも Caravan の引きが足りない時にだけ働く。引きが足りれば式の `min` が和を読まず、植えても同じ枚数を出す。

### 偏らせた探し

全部の実行を `NATURAL_BIAS=1` で動かすと、どの対局の王国にも Possession、Chapel、Caravan、Outpost、Militia、Throne Room を入れ（残りの4種は等しい確からしさで選ぶ）、Chapel は廃棄できる時はいつも1枚を廃棄する（デッキが小さくなる）。種 101、102、103 で手ごとに 40,000 局を1回ずつ動かした（`NATURAL_BIAS=1 NATURAL_GAMES=40000 NATURAL_SEED=<種> NATURAL_POOL=33 cargo test --release --locked --lib natural::tests::the_turn_sequence_holds_in_many_natural_games -- --include-ignored --nocapture`。33 種の組。機械は下の「数」の節と同じ）。どれも `wrong=0` だった。

| 種 | 1行目（両方の手） | 4行目（場合の数え） | 比べなかった手札 |
|---|---|---|---|
| 101 | `games=80000 capped=1384 boundaries=10079207 jumps=698 ... wrong=0 seconds=225.5` | `short_outpost_hands=122 short_caravan_draws=3128 short_several_draws=215 set_aside_returns=8723 short_with_set_aside=1823 draws_from_returned=28 owed_from_possessed=2802 changed_before_start=537667 set_aside_unseen=1168` | `short_hands=1837277 start_hands_unseen=803856` |
| 102 | `games=80000 capped=1434 boundaries=10136159 jumps=745 ... wrong=0 seconds=231.1` | `short_outpost_hands=112 short_caravan_draws=2896 short_several_draws=200 set_aside_returns=8492 short_with_set_aside=1696 draws_from_returned=28 owed_from_possessed=2635 changed_before_start=538919 set_aside_unseen=1011` | `short_hands=1899975 start_hands_unseen=847432` |
| 103 | `games=80000 capped=1435 boundaries=10152103 jumps=672 ... wrong=0 seconds=176.6` | `short_outpost_hands=109 short_caravan_draws=2972 short_several_draws=232 set_aside_returns=8716 short_with_set_aside=1704 draws_from_returned=24 owed_from_possessed=2749 changed_before_start=539826 set_aside_unseen=1038` | `short_hands=1892107 start_hands_unseen=851071` |

読み方:

- 表の場合のうち、数えのあるものは3つの種のどれでも起きた。足りない Clean-up（`short_hands`）、Outpost の後の足りない手札、山札と捨て札が空の Caravan の引き（2つ以上の引きを含む）、脇に置いて戻した札、脇に置いた後の足りない Clean-up、戻った札を引いた Caravan（24 から 28 回）、Possession のターンで使った Caravan の引き、ターンの前に変わった手札。偏らせない全部の実行（下の「数」の節）では、戻った札を引いた Caravan は 0 回、Outpost の後の足りない手札は 5 回だった。
- 数えのない場合（Bureaucrat、Harbinger、Artisan、Council Room、Moat）は、この実行が出会ったかを示さない。Militia と Bureaucrat と Council Room は `changed_before_start` に、ほかの種類と区別せずに入る。Harbinger、Artisan、Bureaucrat、Council Room、Moat は、偏らせた王国では残りの4種に選ばれた時だけ入る。これらは組んだテストだけが確かめる。
- 偏らせた対局は、Chapel でデッキが小さくなり、1,000 ターンで打ち切るものが出た（`capped` 1,384 から 1,435）。打ち切りまでの境目は比べている。比べなかったターンの始め（`start_hands_unseen`）は 80 万から 85 万で、偏らせない実行の 46,932 より多い。小さいデッキでは、財宝の決定も買う決定も選べる手が1つになり、`auto_single` を入れた対局でターンの最後の決定が Action のフェイズのもの（Militia の相手の捨てる選択など）になりやすいためと読む（推論。比べなかった理由ごとには数えていない）。`set_aside_unseen` も 1,011 から 1,168 あった。
### ガード

照合は、場合に届かなかった実行を落とす（どれかの数が 0 ならテストが落ちる）。小さい実行（手ごとに 40 局）が求めるのは `games`、`boundaries`、`outpost_turns`、`possessed_turns`、`possessed_decisions`、`owed_draws`、`owed_after_another_turn`、`changed_before_start` と、組に Ratcatcher がある時の `start_trashes` である。33 種の組の 16 の種（既定と 1 から 15）での最小は、`games` 80、`boundaries` 8033、`outpost_turns` 103、`possessed_turns` 7（種 3）、`possessed_decisions` 28（種 3）、`owed_draws` 85、`owed_after_another_turn` 83、`changed_before_start` 296、`start_trashes` 98（種 5）で、16 の種のどれも `wrong=0` だった（`NATURAL_POOL=33 NATURAL_SEED=<種> cargo test --release --locked --lib natural::tests::the_turn_sequence_holds_in_natural_games -- --nocapture`、既定の種は `NATURAL_SEED` なし）。ガードの 0 から最も近いのは `possessed_turns` の 7 である。`lapsed`、`ends_with_turns_waiting`、`ties`、`short_hands`、`set_aside_returns` は最小が 1、0、0、0、0 まで下がるので、全部の実行だけが求める。組に Royal Carriage がある時は、全部の実行だけが `carriages_staying` を求める（16 の種で 0 から 8、既定の種と種 3 で 0）。照合が `start_trashes` を数えない植えでは、小さい実行が `natural: no start_trashes in these games` で落ちる。

## Kani による列の証明

`engine/src/turn.rs` の末尾の `#[cfg(kani)] mod proofs` に、2つの証明がある。Kani 0.68.0（CBMC 6.11.0）で `cd engine && cargo kani` と動かす。入力は、4 項目までのどの列（項目は Outpost のターンか Possession のターン、どちらのプレイヤーのものでも）、そのターンに得たどの組、`take` が読む前のターンの欄（プレイヤー、種類、番号、前のターンが同じプレイヤーか）のどの値でもよい。たどり着けるかは問わない。ループの展開は 6 回までで、展開が足りたことも Kani が確かめる（`unwinding assertion` が全部 SUCCESS）。

- `end_turn_keeps_every_turn_earned_or_counts_it_dropped`: `ExtraTurns::end_turn` は panic せず、列は 4 を超えない。待っていたターンはそのままの順で残り、得たターンは Outpost のターンを先に、空きがある間だけ後ろに入る。`dropped` は、入りきらなかった数だけちょうど増える。そのターンに得たものは空に戻る。`dropped` は 255 で止まるので、254 未満から始める。
- `take_hands_out_only_what_the_limits_allow`: `ExtraTurns::take` は panic せず、通常のターンも、2023 年の2つの制限が許さないターンも、待っていなかったターンも出さない。前のターンのプレイヤーの待つターンを全部見てから、相手のものに移る（Q-0011 の今の読み）。列から出たものは、種類ごとに、出したターンと、行わなかったと数えたターンの和にちょうど等しい。行わなかったターンは、制限が許さないものだけである。残りの列は順を保つ。何も出さない時は列が空である。

数は下の「数」の節にある。Kani が言えないこと: どのターンを文書が待たせるか、カードの使用、Clean-up、A1、ゲームの終わり。これらは探索と照合が受け持つ。CI の機械には Kani がないので、CI は動かさない。

## 見つけたこと

範囲の中で、今のコードはどの性質も破らない。下の実行で、探索の8つの性質の違反は全部 0、鍵の食い違いも 0、自然な対局の照合の違いも 0 で、Kani の2つの証明はどちらも通った。

## 数

この節の数は、Kani の証明を除き、2026-12-22 に Apple M1（8 コア、16 GiB。別の作業者のビルドと共有し、負荷の平均は 13 から 15 だった）で、`CARGO_BUILD_JOBS=4 CHECK_THREADS=4 RUST_TEST_THREADS=4` を付けて測った1回の実行の出力である。王国の組は既定の 33 種（`NATURAL_POOL` なし）。再現するコマンドは `.claude/skills/verify-turn-sequence/SKILL.md` にある。

探索と照合のテスト（`cd engine && cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture`）は全部通った（release のビルドの後、121 秒）。時間は参考の値で、この機械を他の作業と分け合うので数えない。

`cd engine && cargo kani`（78f4f2c、2026-12-17。Kani が入っていた前の機械で、スキル verify-turn-sequence が共有の Apple M4 Max と書く機械）は 2 つの証明とも通った（`Complete - 2 successfully verified harnesses, 0 failures, 2 total.`）。`take_hands_out_only_what_the_limits_allow` は `** 0 of 560 failed (4 unreachable)`、`end_turn_keeps_every_turn_earned_or_counts_it_dropped` は `** 0 of 317 failed (1 unreachable)` である。届かない確かめ（unreachable）は、Kani の出力では書式の組み立てや揃えの確かめなど、標準ライブラリの中のもので、証明の assert ではない。 今の機械（Apple M1）には Kani がないので、測り直していない。

自然な対局の照合の全部の実行（手ごとに 20,000 局、33 種の組。上の `verify_turns` のコマンドの中の `the_turn_sequence_holds_in_many_natural_games`）の出力:

- `natural full agent=Uniform: games=20000 capped=13 boundaries=2622673 jumps=330 outpost_turns=10773 possessed_turns=68 lapsed=57 ends=19987 ends_with_turns_waiting=141 ties=1722 wrong=0 seconds=71.6`
- `natural full agent=Greedy: games=20000 capped=32 boundaries=1657691 jumps=222 outpost_turns=59863 possessed_turns=14436 lapsed=3575 ends=19966 ends_with_turns_waiting=783 ties=500 wrong=0 seconds=48.8`
- `natural full both agents: games=40000 capped=45 boundaries=4280364 jumps=552 outpost_turns=70636 possessed_turns=14504 lapsed=3632 ends=39953 ends_with_turns_waiting=924 ties=2222 wrong=0 seconds=120.5`、`natural full both agents: hands=4195832 short_hands=58971 start_hands=4193260 owed_draws=74899 owed_after_another_turn=72165 start_hands_unseen=46932 in_play=4239859 thrones_unseen=1431 decisions=21051407 possessed_decisions=74546`、`natural full both agents: max_turn=1001 max_discard=103 min_deck=0`、`natural full both agents: short_outpost_hands=5 short_caravan_draws=85 short_several_draws=4 set_aside_returns=2065 short_with_set_aside=8 draws_from_returned=0 owed_from_possessed=652 changed_before_start=188203 set_aside_unseen=218 start_trashes=116838 carriages_staying=1792 carriage_calls=24553 calls_unseen=2`

1,000 ターンで打ち切った対局（`capped` 45）と、比べなかったターンの始め（`start_hands_unseen` 46,932）がある。打ち切りまでの境目は比べている。Royal Carriage の数えは `carriages_staying=1792 carriage_calls=24553 calls_unseen=2` である。

ふつうの `cargo test` が動かす手ごとに 40 局の `the_turn_sequence_holds_in_natural_games` は、同じ形の行を出す。

全範囲（`the_turn_sequence_holds_for_every_order_of_plays`、鍵ごとに最大 64 の証人）の出力:

- `auto_single` を切った時: `full auto_single=false: keys=20 witnesses=1280 transitions=163840 keys_with_several_witnesses=20 witness_pairs=1260 outcomes_compared=161280 key_mismatches=0 panics=0 seconds=8.7` と `full auto_single=false: longest_queue=3 ends=81920 ends_with_turns_waiting=78848 ties=81920 turns_with_no_decision=0 most_turns_per_step=1 several_waiting=12288 choice_dependent=0 boundaries_unobserved=0 possessed_decisions=526848`。性質ごとの `checked` と `violations` は、P1 81920 と 0、P2 81920 と 0、P3 81920 と 0、P4 1609600 と 0、P5 81920 と 0、P6 1397632 と 0、P7 81920 と 0、P8 81920 と 0。
- `auto_single` を入れた時: `full auto_single=true: keys=20 witnesses=1208 transitions=231936 keys_with_several_witnesses=20 witness_pairs=1188 outcomes_compared=228096 key_mismatches=0 panics=0 seconds=13.0` と `full auto_single=true: longest_queue=3 ends=77312 ends_with_turns_waiting=74240 ties=77312 turns_with_no_decision=77312 most_turns_per_step=2 several_waiting=17664 choice_dependent=0 boundaries_unobserved=30144 possessed_decisions=369243`。P1 154624 と 0、P2 231936 と 0、P3 154624 と 0、P4 1384729 と 0、P5 201792 と 0、P6 1008441 と 0、P7 77312 と 0、P8 77312 と 0。

数の読み方:

- `keys` はたどり着いた鍵の数、`witnesses` は証人の数（全部の遷移を動かした状態の数）、`transitions` は証人の数と1節点の遷移の数（切った時 128、入れた時 192）の積である。`witness_pairs` は最初の証人と比べた証人の数、`outcomes_compared` はそこで比べた遷移の数である。入れた時の証人が 1,280 に届かないのは、鍵によっては、外した部分の組が 64 通りもなかったためである。
- `longest_queue=3`: 列は、どのフレームの後でも 3 項目を超えなかった（容量 4）。
- `ends_with_turns_waiting`: 終わりの遷移のうち、文書の上で追加ターンが待っていたもの。そのどれでも、ターンは始まらなかった（P7）。
- `ties`: 終わりのうち同点だったもの（両方 28 点なので全部）。
- `turns_with_no_decision`: 決定を1つも返さないターンを挟んだ遷移。`most_turns_per_step=2` は、1回の `step` が始めたターンの最多である。
- `several_waiting` と `choice_dependent`: 上の「性質」の節の終わり。

縮めた実行（`the_turn_sequence_holds_in_the_reduced_scope`、同じ遊び方で鍵ごとに最大 3 の証人）は、ふつうの `cargo test` が動かす。同じ実行で `reduced auto_single=false: keys=20 witnesses=60 transitions=7680 keys_with_several_witnesses=20 witness_pairs=40 outcomes_compared=5120 key_mismatches=0 panics=0 seconds=0.4` と `reduced auto_single=true: keys=20 witnesses=60 transitions=11520 keys_with_several_witnesses=20 witness_pairs=40 outcomes_compared=7680 key_mismatches=0 panics=0 seconds=0.6` を出し、8つの性質はどれも `checked` が 0 でなく `violations=0` だった。全部の実行は release でも数秒から 40 秒かかるので、ふつうの `cargo test` には縮めた実行と 40 局の照合だけを入れ、ほかの4つは `#[ignore]` にして、release で動かす。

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

植えは、リポジトリにない未追跡のスクリプトで、エンジンの写しに入れて動かした。`n_`、`r_`、`f2_`、`c3_`、`o1_`、`o2_`、`k_` で始まる名前と `spec_ignores_the_trash` は、そのスクリプトの中の植えの名前で、エンジンのコードの名前ではない。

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

照合の数えのガード（数が 0 ならテストが落ちる）のうち、`changed_before_start` と `set_aside_returns` を 0 にする植えはない。この2つのガードが実際に落ちることは、植えでは確かめていない。

### 同じ植えを3つの確かめで

植えを、探索の2つのテスト（縮めたもの、全範囲）と自然な対局の照合の2つのテスト（手ごとに 40 局、20,000 局）で、release で動かした（未追跡の `scratch/plants.py`。`cargo test --release --locked --lib -- verify_turns::tests::the_turn_sequence_holds verify_turns::natural -- --include-ignored --nocapture` を各写しで1回）。上の 14 は、探索の2つのテストで全部落ちる。照合の数は `natural ... both agents` の行の `wrong=`（違いのあった境目の数）である。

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

照合が通した3つは、自然な対局で起きない場合にだけ働く。3つ待つ列（容量 2 は3つ目を落とす）、あるプレイヤーの追加ターンの直後にそのプレイヤーの Possession のターンが来る順、決定を返さないターン（照合は 33 種の組の全部の実行で `jumps=552` 回出会うが、その後の手札と場は比べない。この表の数は、この組で測り直していない）である。20,000 局の照合は 14 のうち 11 を、CI が動かす 40 局の照合は 8 を落とした。探索は3つとも落とす。

次の3つ（`turn.rs` の `start_turn` と `cleanup_discard` を書き換える）は、探索の2つのテストを通り、照合で落ちる。

| 植え | 探索 | 照合 40 局 | 照合 20,000 局 | 最初の例（印字のまま、前の通常のターンを略す） |
|---|---|---|---|---|
| ターン 12 からは Possession のターンを行わない | 通る | 落ちる（5） | 落ちる（3863） | `... P0's normal turn plays Caravan; P1's normal turn plays Possession; then the engine took P0's normal turn where the documents name P0's possessed turn (P1 decides)` |
| 捨て札が 20 枚以上なら Outpost のターンを行わない | 通る | 落ちる（19） | 落ちる（10609） | `... P1's normal turn plays Outpost; then the engine took P0's normal turn where the documents name P1's Outpost turn` |
| Outpost の3枚を混ぜ直さずに引く | 通る | 落ちる（16） | 落ちる（7586） | `... P1's normal turn plays Outpost; then P1's hand is 2 cards with 0 in its deck and 53 in its discard pile, where the documents draw 3` |

### Kani の植え

`turn.rs` に1つずつ植え、2つの証明を動かした（未追跡の `scratch/kani_plants.py`、`cargo kani --harness <名前>`）。どの植えも、少なくとも1つの証明が `VERIFICATION:- FAILED` になった。

| 植え | 落ちた証明 | 落ちた確かめ（印字のまま） |
|---|---|---|
| Outpost の制限を、直前が Outpost のターンの時だけにする | `take_hands_out_only_what_the_limits_allow` | `a turn the 2023 limits forbid (readings of Q-0017, Q-0018)` |
| Possession の制限をプレイヤーを問わず数える | `take_hands_out_only_what_the_limits_allow` | `a turn left untaken that was allowed (readings of Q-0017, Q-0018)` |
| `end_turn` の空きの確かめを外す | `end_turn_keeps_every_turn_earned_or_counts_it_dropped` | `Inline capacity {N} exceeded: a bound in the capacity table is wrong` |
| `dropped` を数えない | `end_turn_keeps_every_turn_earned_or_counts_it_dropped` | `dropped counts exactly the turns that did not fit` |
| 相手の待つターンを先に探す | `take_hands_out_only_what_the_limits_allow` | `the other player's turn before the previous player's (reading of Q-0011)` |
| Possession のターンを Outpost のターンより先に列に入れる | `end_turn_keeps_every_turn_earned_or_counts_it_dropped` | `an earned turn joins the end, the Outpost turn first` |

空きの確かめを外す植えは、列が 4 に満ちた時にだけ働く。探索と照合では列は 3 を超えないので、この植えでは2つとも通る。

容量を 3 にする植えは、`end_turn` の証明が入った項目を `new.get(joined)` で読むので、添字の範囲外ではなく名のある契約 `an earned turn joins the end, the Outpost turn first` で落ちる。容量 3 の植えは、探索と照合の範囲では振る舞いを変えない。

### 読みと Caravan の植え

次の植えを、エンジンの写しに1つずつ入れ、探索の縮めた実行（通れば全部の範囲）、照合の 40 局と 20,000 局、`natural::tests` の Throne Room の4つのテストを release で動かした（未追跡のスクリプト。読みの植えは上の「未決の質問の読み」の表にある）。照合の数は `both agents` の行の `wrong=` である。

| 植え | 書き換えた所 | 探索（縮めた） | 照合 40 局 | 照合 20,000 局 | 最初の例（照合、印字のまま、前のターンを略す） |
|---|---|---|---|---|---|
| 相手のターンの後の普通のターンで、`auto_single` を切った時だけ Caravan の引きを失う | `start_turn` の保留効果を残す条件 | P4 で落ちる（44） | 落ちる（80） | 落ちる（40588） | `... P0's normal turn (turn 105) plays Caravan; P1's normal turn (turn 106) plays no Outpost, Possession or Caravan; then at the first decision of P0's normal turn (turn 107) P0's hand is 5 cards with 37 in its deck and 6 in its discard pile, where it held 5 (when the turn began) and was owed 1 Caravan draws` |
| Possession のターンの次のターンだけ Caravan の引きを失う | 同じ所 | P4 で落ちる（1124、1736） | 落ちる（2） | 落ちる（488） | `... P0's possessed turn (P1 decides) (turn 53) plays Caravan; then at the first decision of P0's normal turn (turn 54) P0's hand is 5 cards ...` |
| Caravan の次のターンの引きを2枚にする | `caravan.rs` の `NextTurn::resume` | P4 で落ちる（2196、3694） | 落ちる（165） | 落ちる（73920） | `... then at the first decision of P0's normal turn (turn 107) P0's hand is 7 cards ...` |
| ターンの始めの窓を相手のものにする（引きが違うプレイヤーのターンに起きる） | `start_turn` の窓 | P4 と P5 で落ちる | 落ちる（252） | 落ちる（114573） | `... P1's normal turn (turn 56) plays Caravan; then P1's hand is 6 cards with 18 in its deck and 6 in its discard pile, where the documents draw 5` |
| Throne Room の連なりを不動点までたどって残す（直接 Duration を使っていない外側も残す） | `zones.rs` の `Zones::staying` | P5 で落ちる（960、1524） | 通る | 落ちる（28） | Throne Room のテスト4つが全部落ちる。1つ目のテストは `left: ([1, 1, 1], [1, 1, 2])`、`right: ([1, 1, 1], [1, 1, 1])`（左がエンジン） |
| どの札を使った Throne Room も残す | `Zones::staying` | P5 で落ちる（2220、4785） | 落ちる（34） | 落ちる（21074） | 同じく4つが落ち、1つ目のテストは同じ印字 |

照合をどちらの大きさでも通る植えは9つである。探索が落とすもの: 列の容量 2、Possession の制限を外す、A1 を外す、行わなかったターンを行ったと数える、`dropped` を数えず容量 2、`return_first` を普通のターンだけにする。Kani だけが落とすもの: 制限が番号を読まない。どれも落とさないもの: 容量 3 と `dropped` を数えない植え（範囲の中で振る舞いを変えない。容量 3 は Kani の `k_capacity_three` が落とす）。

### 手札の植え

手札の場合ごとの植え（`n_` で始まるもの）を、エンジンの写しに1つずつ入れ、探索の縮めた実行（通れば全部の範囲）、`natural::tests::`（組んだテストと 40 局の照合）、照合の 20,000 局を release で動かした（未追跡のスクリプト）。

| 植え | 書き換えた所 | 探索（縮めた、全部） | 照合 40 局 | 照合 20,000 局 | 落ちた組んだテスト |
|---|---|---|---|---|---|
| `n_clean_up_draw_without_a_shuffle` | `cleanup_discard` の引き | P4 で落ちる | 落ちる（43114、`outpost_turns` も 0） | 落ちる（21534617） | 12 |
| `n_caravan_draw_without_a_shuffle` | `caravan.rs` の `NextTurn::resume` | 通る | 落ちる（2） | 落ちる（3401） | 4（山札の尽きた引き、3つの引き、戻った札を引く対局、Militia） |
| `n_set_aside_never_returns` | `end_turn` の戻し | 通る | 違いなし（`wrong=0`） | 通る | 2（戻った札を引く対局は違いで、Caravan のない方は数えで） |
| `n_set_aside_returns_before_the_clean_up_draw` | `cleanup_discard` と `end_turn` | 通る | 違いなし（`wrong=0`） | 落ちる（1） | 2（どちらも違いで） |
| `n_other_player_drawn_back_to_five_at_clean_up` | `cleanup_discard` | P4 で落ちる | 落ちる（273） | 落ちる（135462） | 1（Bureaucrat） |
| `n_first_hand_of_four_for_p1` | `setup.rs` の最初の手札 | 通る | 落ちる（80） | 落ちる（40000） | 1（数えが変わる Council Room のもの） |

脇に置いた札の2つの植えは、自然な対局ではほとんど働かない。戻らない植えは 20,000 局の照合を通り、Clean-up の前に戻す植えは 20,000 局で1回だけ落ちた。戻った札を引く Caravan は、偏らせない全部の実行で 0 回だったからである（上の「偏らせた探し」）。この2つを落とすのは組んだテストである。探索は脇に置く札を持たないので、どちらも通る。

## 手で作った型との比べ

- 別の作業者が手で書いた型（`review_turns.rs`、リポジトリにない）は、同じ遊び方（Throne Room で Throne Room を使う組を除く 48 通り、`auto_single` は切った時）を、細かい鍵（この検証の鍵に、通常のターンの数の差、各プレイヤーの場の札、保留効果、前のターン、文書の待つターンを足したもの）で合わせ、`closure: nodes=433 transitions=41568 ends=20784` を出した（リポジトリの外の型の出力で、再現するコマンドはない）。この検証の手の置き方で同じ鍵を使うテスト（`reviewer_a_s_closure_in_this_harness`、`#[ignore]`）は、`reviewer key: keys=433 witnesses=433 transitions=41568 keys_with_several_witnesses=0 witness_pairs=0 outcomes_compared=0 key_mismatches=0 panics=0 seconds=0.6` と `reviewer key: longest_queue=3 ends=20784 ...`を出す。節点と遷移の数は同じである。この検証の鍵では、同じ範囲が 20 の鍵に閉じる。細かい鍵の残りの部分のうち、場の札と保留効果がターンの並びに効かないことは、上の証人の比べで確かめた。前のターンの種類は証人を選ぶ組に入れていない。
- `turn.rs` の型のテスト（`the_queue_takes_the_turn_the_page_s_rule_takes`、`an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s`）は `ExtraTurns` だけを手で組んだ点で動かす。この検証はそれに加えて、カードの使用、Clean-up、A1、ゲームの終わり、同点の決まりを本物の手順で通し、`auto_single` を入れた時の決定を返さないターンも含める。

## 確かめていないこと

- 範囲の外の全部（上の「範囲」）。とくに、1ターンの中の使う順、獲得（Possession のターンで操る人に行くこと）、3つの山の終わり、3人以上。
- `auto_single` を入れた時、決定を返さないターン（上の「数」の節の `turns_with_no_decision`）の直前のターンが同じプレイヤーのものだと、その直前のターンの Clean-up の後の手札と場は、次の節点では見えない（`boundaries_unobserved`）。同じ節点から同じ組を、次の手札に Village を入れて動かす遷移では、その Clean-up の後に節点があり、手札と場を確かめている。2つの遷移は、ターンのプレイヤーの次の手札の1枚と相手の手札に Village があるかだけが違う。この2つが同じ Clean-up を通ることは推論で、比べてはいない。
- 証人にならなかった状態。鍵が足りることは、各鍵の最大 64 の証人と全部の遷移で確かめた。
- 文書の規則そのものが正しいか。Q-0011 は回答済みでエンジンの読みはその答えである。Q-0017 は回答済み、Q-0016 と Q-0018 はユーザーが分からないと答えたので、その読みは外から確かめた規則ではない。Q-0026 は未回答である。この検証は、エンジンが文書の読みどおりに動くことを確かめる。
- 探索が手で置く部分（上の「通った時に言えること」）は、自然な対局の照合が、対局が出会った場合だけを確かめる。照合は3つ待つ列に出会わず、これは探索だけが確かめる。決定を返さないターンには出会う（`jumps=552`）が、その後の手札と場は比べず、そこも探索だけが確かめる。
- 照合は、1ターンに何を使ったかを決定の流れから数える。`auto_single` を入れた対局で Throne Room が Throne Room を使った境目（`thrones_unseen`）では、Throne Room の枚数を比べていない。決定を返さないターンを挟んだ境目では、手札と場を比べていない。ターンの始めの手札は、他のプレイヤーの Action のフェイズの決定から1回の `step` で始まったターンでは比べていない（`start_hands_unseen`）。その `step` の中で、相手の攻撃などで見えないまま手札が変わりうるからである。 Royal Carriage の呼び出しのうち、使い直した札が `Resolving` から分からないものも、その後を比べない（`calls_unseen`）。
- 探索では、ターンの始めの手札を、節点の写しで始めの選択に答えて見る。決定を返さないターン（`auto_single` を入れた時）の始めの引きは、そのターンの Clean-up で手札ごと捨てられるので、見えない。
- 手札の比べは、照合が読んだ枚数の和（手札、山札、捨て札、脇に置いた札）を信じる。エンジンが札を失う、または増やす誤りは、和ごと変わるので、手札の比べでは見えないことがある（札の数そのものは確かめていない）。脇に置いた札を廃棄置き場に失う植えは、動かしていない。
- 偏らせた実行では、比べなかったターンの始め（`start_hands_unseen`）が種ごとに 80 万から 85 万あった（33 種の組）。その理由ごとの数は出していない。
- Kani の証明は、列の2つの関数だけについてである。入力の列は 4 項目まで（容量）、`dropped` は 254 未満から始める（255 で止まる数え方なので）。どのターンを文書が待たせるか、カードの使用、Clean-up、A1、終わりは言わない。CI は Kani を動かさない。

## 次の対象の候補

観測（`observe.rs`）が、Possession のターンの間に操る人へ見せる札と見せない札。今は二つの世界の検査が見る側ごとに標本で確かめている。同じ明示的な状態探索で、Possession のターンの全部の遷移について、見る側の観測が等しい2つの世界を作って比べられる。新しい道具は要らない。
