# AI の基準線: 固定の買い方則の bot と、測った勝敗表

AI の道の最初の単位 `ai-baseline-bots` の記録である。学習の前に、固定の買い方則に従う bot と、bot どうしの勝敗の表を置き、後のエージェントが超える相手を測った数にする。実装は `python/src/dominion/bots.py`、表を出す手順は `python/examples/baseline.py`、テストは `python/tests/test_bots.py` である。計算機は Apple M1（8 コア）で、別のエージェントが隣でビルドしていた。

## 1. 方策が見られるもの

買い方則に要るものと、行（`obs`）と合法手の印（`mask`）が持つかどうか。出典は [batch-and-python.md](../design/batch-and-python.md) の符号化の表（版 2）と、`python/src/dominion/policies.py` の `BigMoney` である。

| 要るもの | 行と印が持つか | 今の `BigMoney` の得かた |
|---|---|---|
| 買う時点のコイン | 持たない。Buy の決定の `mask` が、買える札（コインが足りて、山があり、合法な札）だけを立てる | `Province`、`Gold`、`Silver` の順に `mask` が立っていれば買う。コインの数は読まない |
| 残りの買い数 | 持たない。Buy の決定が出ることが、まだ買えることを示す | 同じ。決定が出るたびに `mask` を読む |
| 自分の山札の中身（札ごと） | 持つ。`known` の自分の 6 区画（手札、山札、捨て札、場、酒場マット、脇）の和。自分の札は山札の中も枚数が分かる | 使わない |
| 山の残り（Province の残りを含む） | 持つ。`known` の Supply の区画 | 使わない。山が空なら `mask` が立たないことだけに頼る |
| フェイズと尋ねる側 | 持つ。`asker_kind`（0 はターンの構造）、`asker`（フェイズの番号）、`step` | `asker_kind == 0`、`step == 0`、`asker` でフェイズを見て答えを分ける |
| 決める人 | 持つ。`viewer`（行は決める人の観測）、`seat` | 行ごとに自分の `obs` を読むので、席は気にしない |
| ターンの番号 | 持つ（`turn_number`）。Outpost と Possession のターンも 1 つずつ番号を使う | 使わない |
| 財宝を出す | `mask` のモード 0 が「出せる財宝を全部出す」 | モード 0 を選ぶ |

`bots.py` の `View` は、行から「自分の山札の札ごとの枚数」と「山の残り」を読む。テスト `test_the_view_reads_the_own_deck_and_the_piles_of_real_rows` が、実際の局の 300 回の `step` で、自分の 6 区画の枚数の和が `size` の和と等しいこと、始めの山札が Copper 7 と Estate 3 で Province の山が 8 であることを確かめる。

## 2. bot

買い方則は `Rule(札, 条件...)` の並びで、上から読み、その札を `mask` が出していて、条件が全部成り立つ最初の規則を買う。どれも成り立たなければ買わない（Stop）。条件は `PileAtMost(札, n)`（山の残りが n 枚以下）、`OwnAtMost(札, n)`（自分の山札にその札が n 枚以下）、`OwnTotalAtLeast(n)`（自分の山札が n 枚以上）の 3 つで、どれも 1 の表の「持つ」ものだけを読む。

| bot | 買い方則（上から） | Action フェイズ |
|---|---|---|
| `BigMoneyRule`（表では BigMoney） | Province、Gold、Silver | 何も出さない |
| `BigMoneyGreening` | Province、Duchy（Province の残りが 4 以下）、Estate（残りが 2 以下）、Gold、Silver | 何も出さない |
| `BigSmithy` | Greening の Gold の次に Smithy（持つ枚数が 0）、Smithy（1 枚で、山札が 16 枚以上）、そして Silver | Smithy を出す |
| `BigMilitia` | BigSmithy の Smithy を Militia にしたもの | Militia を出す |

札の選びの理由。Smithy は 3 枚引く終端の札（終端は 1 ターンに 1 枚しか出せず、Village を買わない bot では 2 枚目が手札に重なると 1 枚が死ぬので、2 枚目は山札が 16 枚になってから買う）。Militia は引かず、+2 コインと相手の手札を 3 枚にする攻撃を持つ終端で、Village なしでも 1 回出すだけで値打ちが出る「荷」の札である。どちらも準備が受け入れる札で、Witch のように呪いの山の状態に左右されるものより規則が短い。しきい値（Province の残り 4 と 2、山札 16 枚、2 枚まで）は調整していない。

`BigMoneyRule` は既存の `policies.BigMoney` と同じ答えを返す。テスト `test_the_rule_form_of_big_money_answers_as_the_old_class_did_on_every_row` が、2 つに同じ種を渡し、ランダムな王国と固定の王国のそれぞれ 200 局で、全部の行の答えが等しいことを確かめる（同じ `obs` と `mask` に両方を呼ぶ）。

### bot が出会う、買い以外の決定の既定

どの bot も同じである。

| 決定 | 既定 |
|---|---|
| Action フェイズ、`step == 0` | 持つ `PLAYS` の札を出す（BigSmithy は Smithy、BigMilitia は Militia）。なければ Stop |
| Treasure フェイズ、`step == 0` | 出せる財宝を全部出す（モード 0） |
| Buy フェイズ、`step == 0` | 上の買い方則。なければ Stop |
| そのほか全部（Militia を受けた時の捨て、Moat などの反応、札の中の選択、`step` が 0 でないターンの構造の決定、Debt の返済） | 合法手から一様に無作為。bot 自身の種から作る生成器で選ぶ（`Uniform`） |

種が同じなら、同じ局に同じ答えを返す（テスト `test_a_bot_is_reproducible_from_its_seed`）。Debt を返す手（モード 7）は取らないので、Debt の札を買う王国では返済を無作為に任せる。表の王国には Debt の札がない。

## 3. 基準線の表

コマンド（作業ディレクトリは `python/`）: `uv run --locked python examples/baseline.py --games 2000 --rows 256 --seed 1`。組ごとに 2 つの固定の王国で 2000 局ずつ、先手は 1 局おきに入れ替わる（各 bot が 1000 局ずつ先手）。組 k は環境の種 `1 + k`、bot の種は環境の種に 1000 と 2000 を足したもの。ターンの上限は既定の 1000。計算機は M1。壁時計は 122.2 秒（スクリプト自身の計時。`time` は 2 分 2.3 秒）。

王国 K1: Smithy、Militia、Village、Market、Cellar、Moat、Chapel、Witch、Library、Moneylender。王国 K2: Smithy、Militia、Mine、Remodel、Workshop、Festival、Laboratory、Council Room、Gardens、Bandit。

列は、A の勝ち（率と局数）、B の勝ち、引き分け、ターンの上限で打ち切られた局数、終わりのターン番号の平均、z、半々との違い。ターン番号は両者の手番を 1 つずつ数えるので、1 人 20 ターンの局は 40 である。率は上限で終わらなかった局（どの表でも全局）で割る。

K1:

| A | B | A wins | B wins | ties | cut by limit | mean turns | z | difference vs 50:50 |
|---|---|---|---|---|---|---|---|---|
| Uniform | BigMoney | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 52.2 | -44.72 | outside |
| Uniform | BigMoneyGreening | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 61.5 | -44.72 | outside |
| Uniform | BigSmithy | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 60.4 | -44.72 | outside |
| Uniform | BigMilitia | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 61.2 | -44.72 | outside |
| BigMoney | BigMoneyGreening | 0.166 (332) | 0.802 (1604) | 0.032 (64) | 0 | 35.0 | -28.91 | outside |
| BigMoney | BigSmithy | 0.051 (102) | 0.930 (1861) | 0.018 (37) | 0 | 33.2 | -39.70 | outside |
| BigMoney | BigMilitia | 0.015 (31) | 0.981 (1961) | 0.004 (8) | 0 | 39.9 | -43.24 | outside |
| BigMoneyGreening | BigSmithy | 0.227 (453) | 0.713 (1425) | 0.061 (122) | 0 | 36.0 | -22.43 | outside |
| BigMoneyGreening | BigMilitia | 0.068 (135) | 0.916 (1833) | 0.016 (32) | 0 | 42.1 | -38.28 | outside |
| BigSmithy | BigMilitia | 0.225 (449) | 0.735 (1469) | 0.041 (82) | 0 | 40.4 | -23.29 | outside |

K2 は、Uniform を含まない 6 組が K1 と全部の列で同じだった（同じコマンドの出力の K1 と K2 の行を、行ごとに比べた）。bot が札を買う条件が、Smithy と Militia 以外の王国の札を読まないので、王国の残りの札は bot どうしの局に影響しない。Uniform を含む組だけが違う（Uniform が王国の札を無作為に買うため）:

| A | B | A wins | B wins | ties | cut by limit | mean turns | z | difference vs 50:50 |
|---|---|---|---|---|---|---|---|---|
| Uniform | BigMoney | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 52.3 | -44.72 | outside |
| Uniform | BigMoneyGreening | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 60.4 | -44.72 | outside |
| Uniform | BigSmithy | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 59.3 | -44.72 | outside |
| Uniform | BigMilitia | 0.000 (0) | 1.000 (2000) | 0.000 (0) | 0 | 60.9 | -44.72 | outside |

先手の勝ち: K1 も K2 も、勝敗のついた 20,000 局で先手が 0.508。

### 差が二項の散らばりの外か

勝ちと負けだけを数え（引き分けは除く）、半々のもとで 勝ち数 − 負け数 を 勝負のついた局数の平方根で割った z を出した。`|z| > 1.96`（両側 5%）なら「外」。局は互いに独立で、1 つの種だけで測った。結果は、10 組の全部が外である（|z| は最小で 22.43、BigMoneyGreening 対 BigSmithy）。順は Uniform < BigMoney < BigMoneyGreening < BigSmithy < BigMilitia で、隣どうしの差もすべて外である。

## 4. 見えないもの

bot の買い方則は 1 の表の「持つ」ものしか読まなかったので、この単位は行にも印にも何も足していない。次のものは行と印にないので、規則は読めない。後の単位で足すかは統括が決める。

- そのターンのコインの数。`mask` で買える札が分かるだけで、「コインが 11 あるので Province と Silver」のような規則や、余りのコインを見る規則は書けない。
- 残りの Buy と Action の数。Action の札を出せるかは `mask` が示すが、あと何枚出せるかは見えない。
- 相手の手札と山札の中身（行は `unknown` の枚数しか持たない）、相手のコイン。
- 待っている効果（Caravan の次のターンの引き、Outpost の追加ターン）と、選んでいる途中の集合（Cellar、Chapel の途中）。詳しい一覧は設計書の「版 2 が持たないもの」。

## 5. 測っていないこと

- 既定（買い以外の決定を一様に無作為にすること）が結果に与える影響。BigMilitia に当たった bot は、捨てる札を無作為に選ぶので、Militia の勝ちは実際の差より大きい可能性がある（測っていない）。捨てる札を決める既定に替えた時の表は測っていない。
- しきい値（4、2、16 枚、2 枚まで）の良し悪し。調整していない。
- Village や Market のある engine 型、Witch、Chapel を使う bot。
- 王国の違い。K1 と K2 で bot どうしの結果が同じだったのは、bot が王国の他の札を買わないからで、王国が結果に影響しないことの証拠ではない。
- 種の違い（1 つの種だけ）と、組ごとの先手の効果（全体の先手の勝ち 0.508 だけを出した）。引き分けを除いた z は、引き分けが多い組の差の大きさを表さない。
- Possession と Outpost の王国、Debt の札の王国での勝敗。テストは、ランダムな王国でどの bot も合法手だけを返すことまでを確かめる（200 局、`test_every_answer_is_legal_over_200_games_in_random_kingdoms`）。
- ターンの上限（1000）で打ち切られた局は、この表では 0 だった。
