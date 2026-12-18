# 別の札を置いたまま使う群の手順のモデル（M1）

次のカードの群は、場にある札とは別の札を使う。Band of Misfits と Overlord は Supply の札を山に置いたまま使い、Inheritance を買ったプレイヤーのターンの Estate は脇の札を置いたまま使い、Way of the Mouse は準備で脇に置いた札を置いたまま使う。Throne Room と Royal Carriage は、そうした札をもう一度使う。Overlord は Debt を持ち込む。この単位はエンジンのコードを書かない。今の規則を出典から読み、使う手順を TLA+ のモデルにして TLC で確かめ、カードの単位のコードが満たす性質と、ユーザーにしか決められない問いを出す。

規則の本文はカードごとのページにある。[dark_ages.md](../rules/cards/dark_ages.md)（Band of Misfits）、[empires.md](../rules/cards/empires.md)（Overlord と Debt）、[adventures.md](../rules/cards/adventures.md)（Inheritance と Royal Carriage）、[menagerie.md](../rules/cards/menagerie.md)（Way of the Mouse と Way の一般の規則）。Throne Room がこの群と出会う所は、下の「Throne Room とこの群」に書いた（[dominion.md](../rules/cards/dominion.md) はこの単位の範囲の外）。モデルは [models/play-in-place/](models/play-in-place/) にあり、コマンドはその README にある。

## 出典の記号

wiki のページは、ユーザーが 2026-12-17 に提供した日本語のドミニオン wiki のページで、`sources/wiki-jp/` にある（リポジトリには入れない。[ADR 0007](../adr/0007-external-sources-stay-local.md)）。行番号は、そのファイルの中で節の見出しがある行である。ルールブックは `sources/rulebooks/text/` の文字起こしで、ページは印刷されたページ番号である。ページとルールブックが違う所では、後のエラッタを書いたページが今の規則である（[ADR 0006](../adr/0006-current-edition-only.md)、[ADR 0009](../adr/0009-rulebooks-as-main-rule-source.md)）。

| 記号 | ファイル | 節 |
|---|---|---|
| BM表 | `band_of_misfits.txt`（2026-12-07 の版） | 15 行目の表（名前、コスト、種別）とその下のエラッタの注 |
| BM利用 | 同 | 36 行目「利用法」 |
| BM詳細 | 同 | 62 行目「詳細なルール」。BM例1、BM例2 はその中の例 1（82 行目）と例 2（88 行目） |
| BM離れ | 同 | 96 行目の節（Band of Misfits が場から捨てられる時期） |
| BM置く | 同 | 101 行目の節（置いたまま使うことの意味） |
| BM場外 | 同 | 105 行目の節（使った札が場に出ないこと） |
| BM移動 | 同 | 111 行目の節（自分を動かす指示が失敗すること） |
| OL表 | `overlord.txt`（2026-12-09 の版） | 15 行目の表とその下のエラッタの注 |
| OL詳細 | 同 | 49 行目「詳細なルール」 |
| OLコメント | 同 | 62 行目「コメント」 |
| IN表 | `inheritance.txt`（2026-12-09 の版） | 14 行目の表とその下のエラッタの注 |
| IN詳細 | 同 | 70 行目「詳細なルール」 |
| IN屋敷 | 同 | 91 行目の節（買った人のターンの Estate） |
| IN非手番 | 同 | 142 行目の節（手番でないプレイヤーがその Estate を使う時） |
| RC表 | `royal_carriage.txt`（2026-12-08 の版） | 15 行目の表 |
| RC詳細 | 同 | 39 行目「詳細なルール」 |
| RCコメント | 同 | 74 行目「コメント」 |
| E19表 | `errata_2019.txt`（2025-02-24 の版） | 25 行目「エラッタ」 |
| E19持続 | 同 | 55 行目の節（場に出さずに使った Duration） |
| E19移動 | 同 | 64 行目の節（移動を止める規則） |
| E22命令 | `errata_2022.txt`（2026-05-06 の版） | 183 行目の節（Command を足したエラッタ） |
| R23詳細 | `ruling_2023_overwrite_rewrite.txt`（2024-12-11 の版） | 47 行目「裁定の詳細」 |
| E24王笏 | `errata_2024.txt`（2025-03-04 の版） | 27 行目の節（Sceptre の変更） |
| E24負債 | 同 | 32 行目の節（Debt の規則の変更） |
| E25表 | `errata_2025_02.txt`（2026-01-24 の版） | 34 行目の節（Duration に関わるエラッタの表） |
| E25持続 | 同 | 92 行目の節（Duration の規則の変更） |
| E25負債 | 同 | 115 行目の節（Debt の変更に伴う文面の変更） |
| PO詳細 | `possession.txt`（2026-11-14 の版） | 102 行目「詳細なルール」 |
| POトークン | 同 | 164 行目の節（トークン） |
| DA p.5 | `Dominion-Rules-DarkAges.txt`（2020 年の版） | Band of Misfits の項 |
| EM p.4、p.10 | `Dominion-Empires-Rules.txt` | Debt、Overlord の項（旧い規則） |
| AD p.5〜p.17 | `Dominion-Adventures-Rules.txt`（2015 年の版） | Reserve と Event（p.5）、トークン（p.6）、使うことと場（p.7）、Royal Carriage（p.14–15）、Inheritance（p.17、旧い規則） |
| ME p.3、p.14 | `Dominion-Menagerie-Rules.txt`（2020 年の版） | Way、Way of the Mouse |
| D2 p.14 | `Dominion2nd.txt` | Throne Room |
| S2 p.3 | `Seaside2nd.txt` | Duration |

## 規則の読みのまとめ

カードのページから、手順に効く点だけを並べる。出典はカードのページの各文にある。

| 点 | 読み | 出典 |
|---|---|---|
| 選べる札 | Band of Misfits は「この札より小さい」、Overlord は「5 コイン以下」、Inheritance は「4 コイン以下」の、Supply の Action で、Command でも Duration でもない札。Way of the Mouse は王国にない 2 か 3 コインの Duration でない Action | BM表、OL表、IN表、E25表、ME p.14 |
| Potion と Debt のコスト | どちらかがあれば、コインの上限に入らない | BM詳細、OL詳細、IN詳細、EM p.4 |
| 選ぶ時 | 使うたびに選ぶ。Throne Room で使い直す時も選び直す。Royal Carriage で使い直す時も選び直す（読み: RC詳細 が使い直しを Throne Room の規則に送り、BM詳細 が Throne Room の各使用で選び直すとする） | BM詳細、OL詳細、RC詳細 |
| 互いを使わない決まり | Command の種別は、この種の札が互いを使うのを止めるためにある。Inheritance の Estate も、Inheritance を買った人のターンは Command | DA p.5、E19表、E22命令、IN表 |
| 置いたまま使う | 使った札は場に出ない。自分を動かす指示は失敗し、それを条件にする部分も起きない。Supply から獲得する指示などは働く | BM置く、BM場外、BM移動、ME p.14 |
| 使用の数 | 場の札の使用と、置いたまま使う札の使用は、どちらも Action の使用。場の札が先 | BM例1、IN屋敷 |
| 場に残る | 使った札が場に出ていたら離れたはずの Clean-up まで、場の札（Band of Misfits、Overlord、Estate）が残る。Duration を直接使った札だけが Duration と一緒に残る。Duration は、少なくとも1回の使用が自分の指示に従った時だけ残る | BM離れ、OL詳細、IN屋敷、DA p.5、E19持続、S2 p.3、ME p.3 |
| Way | 置いたまま使う札の使用を含め、Action の札の全部の使用に Way を使える。Way of the Mouse が脇の札を使う使用だけは使えない。ME p.3 を字のとおりに取れば使えるが、ユーザーが 2026-12-17 に Q-0019 に「使えない」と答えた | ME p.3、DA p.5、AD p.7 |
| Royal Carriage | 場に残っている Action の解決の直後だけ。置いたまま使った札には呼べず、それを使った場の札には呼べる。Duration を使い直すと、それが場を離れるまで残る | RC詳細、AD p.14–15 |
| Inheritance の Estate | 買った人のターンだけ、全部の Estate が Command の Action。コストは 2、名前は Estate。脇の札の種別も能力も得ない | IN屋敷、IN詳細 |
| Debt | あると買えない。自分のターンならいつでも 1 コインで1つ返せる。Possession のターンでは操る人が受け取る | EM p.4、E24負債、POトークン |

出典で決まらないことは、[open-questions.md](../rules/open-questions.md) の Q-0019 から Q-0022 にした（下の「ユーザーへの問い」）。Q-0007 と Q-0008 は、この単位が読んだページとルールブックで答えが出たので、同じファイルで閉じた。

## Throne Room とこの群

- Throne Room は手札の Action を1枚選び、2回続けて使う。1回目を解決し終えてから2回目に進み、Action を使わない（D2 p.14）。
- Throne Room で Band of Misfits か Overlord を使うと、使うたびに Supply から選び直す（BM詳細、OL詳細）。1回目の使用で山が空になれば、2回目はその山を選べない（[dark_ages.md](../rules/cards/dark_ages.md) の読み）。
- Band of Misfits と Overlord は Supply の Throne Room を選べる（Command でも Duration でもなく、コストが 4 コイン）。その Throne Room は手札の札を2回使い、手札の Command や Duration も使える（BM詳細）。
- Inheritance を買った人のターンに、Throne Room で手札の Estate を使うと、Estate を2回使い、毎回脇の札を使う（IN屋敷 と D2 p.14 からの読み）。
- Throne Room が Duration を2回使うと、Throne Room もその Duration と同じだけ場に残る（S2 p.3）。残るのは Duration を直接使った札だけである（E19持続）。Supply の Throne Room は場にないので、DA p.5 と BM離れ は、それを使った Band of Misfits が代わりに残ると読める。ユーザーは 2026-12-17 に Q-0020 に答え、Band of Misfits は残らず、そのターンの Clean-up で捨て札になるとした（答え B）。エンジンは B を作る（[dark_ages.md](../rules/cards/dark_ages.md) の「場を離れる時」）。下のモデルの `TRKeeps` は A のままで、走らせ直していない（「確かめていないこと」）。
- 何回か使う札の使用ごとに、Way を使うかを選ぶ（ME p.3）。使用ごとに Royal Carriage を呼べる（RC詳細）。

## モデル

### 道具と、それが答えること

問いは「この群の札をどう重ねても、使う手順は終わり、規則が言う札だけが動き、規則が言う札だけが場に残るか」である。まだコードがないので、エンジンの形に合わせた設計のモデルを TLA+ で書き、TLC で全部の順を調べた。使う手順は入れ子の呼び出しなので、PlusCal の再帰の手続き `Play` で書き、TLA+ に翻訳したものを同じファイルに置いた（`PlayInPlace.tla`）。道具は `.orchestrate/tools/README.md` の TLC（tla2tools v1.8.0 の jar。起動すると `TLC2 Version 2026.12.16.022133 (rev: 7c00e6c)` と表示する）と、その JDK 21 である。

1つの `Play(k, this, of, host, become)` は、1回の使用である。`k` は指示に従う札の種類、`this` は指示の「この札」が指す札、`of` はその使用の札がある所（性質 P3 のための写し）、`host` は使用の後の効果のために場に残る札（エンジンの `Me::host`）、`become` は旧い規則の変種だけが使う。手順は [turn-structure.md](../rules/turn-structure.md) の手順 7 に合わせた。

1. 使用の数を1つ増やす（`PCount`）。
2. Way を使うかを選ぶ（`PWay`）。Way of the Mouse を選ぶと、Mouse の札を `this = Aside("mouse")` で使う。
3. 種類の指示に従う（`PCmd`、`PEst`、`PTR`、`PArm`、`PSimple`）。
4. 解決し終えた直後に、Royal Carriage を呼ぶかを選ぶ（`PRCWin`）。呼ぶと、同じ場の札をもう一度使う。エンジンでは単位 3（PR 32）から動く。

手順のほかに、手順が読まない記録（ghost）を1つ持つ。使用の歴史 `log` で、使用ごとに1項目（使った札の種類、札がある所 `of`、その使用を起こした使用か Royal Carriage の呼び出しの項目の番号 `by`、Way を使わず札の指示に従ったか `own`）と、Royal Carriage の呼び出しごとに1項目を足す。`open` は、まだ解決していない項目の積みで、`by` を決めるためだけにある。手順はどちらも読まないので、手順の動きは変わらない（「数」の、歴史を除いた数え）。性質 P4、P8、P9、P10 は、手順の結果をこの歴史と比べる。

### 抽象の札

各札は、出典の1つの点を動かすために選んだ。

| 種類 | コスト、種別 | 指示 | 動かす点 |
|---|---|---|---|
| `BoM` | 5、Action Command | Supply の札を1枚選び、置いたまま使う | 選べる札、置いたまま使う |
| `Ovl` | 8 Debt、Action Command | 5 コイン以下の札で同じ | Debt のコスト、Command の制限 |
| `Est` | 2、Victory（買った人のターンは Action Victory Command） | 脇の Inheritance の札を置いたまま使う | Inheritance |
| `TR` | 4、Action | 手札の Action を2回使う | Throne Room、場に残る札 |
| `RC` | 5、Action Reserve | +1 Action、自分を酒場マットへ。解決の直後に呼べる | Royal Carriage、自分を動かす |
| `Vil` | 3、Action | +2 Action | 何もしない札 |
| `Exp` | 3、Action | +1 Action、自分を廃棄し、できたら +2 コイン | 自分を動かす、それを条件にする部分 |
| `Dur` | 3、Action Duration | +1 コイン、次のターンまで残る | 場に残る札 |
| `Arm` | 4、Action | 4 コイン以下の札を山札の上に獲得（同じ山でもよい） | 場所への獲得、山の数 |
| `Cns` | 4、Action | +2 コイン、このターンの使用の数と場の Action の数を記録 | 使用と場を数える札 |
| `Pot` | 3 コインと Potion、Action | 何もしない | Potion のコスト |
| Way of the Mouse | Way | Mouse の札を置いたまま使う | Way |

### 範囲（境界）

作ったとおりに書く。

- 手番のプレイヤー1人の Action フェイズと、その後で場に残る札の判定。購入、Night、相手のプレイヤー、Possession は入れていない。
- Supply の各山は1枚。獲得で山は空になる。コストを下げる効果はない。
- 走らせる組（`MC.tla` と各 `.cfg`）:
  - `Commands`: 手札 Band of Misfits、Overlord、Throne Room、Duration。Action 2、酒場に Royal Carriage 1枚。Supply は 11 種全部。
  - `Inherit`: 手番のプレイヤーが Inheritance を買っている。脇の札は 4 コイン以下の5種（`Vil`、`Exp`、`Arm`、`Cns`、`TR`）のどれでも。手札 Estate、Band of Misfits、Duration。Action 2、Royal Carriage 1枚。
  - `Mouse`: Way of the Mouse があり、脇の札は `Exp`（Supply にない）。手札 Throne Room、Village、Band of Misfits。Action 1、Royal Carriage 1枚。
  - 双子の組（性質 P7）: `TwinEstate`（Band of Misfits と Estate）、`TwinOverlord`（Band of Misfits と Overlord）、`TwinMouse`（Band of Misfits と、Way of the Mouse を使った Village）。置いたまま使う札は、どれも `Vil`、`Exp`、`Arm`、`Cns`、`TR` の5種。手札には Duration も1枚あり、`TR` がそれを使える。
  - 広げた組: `InheritWide` と `MouseWide` は、`Inherit` と `Mouse` の酒場の Royal Carriage を2枚に、Supply の各山を2枚にしたもの。
- `MaxDepth = 8`。入れ子の深さは、手続き `Play` の呼び出しの積み（PlusCal の `stack`）の長さで測る。Royal Carriage の使い直しは手続きの最後の呼び出しなので、PlusCal はそれを積みに足さない（末尾の呼び出し）。使い直しの数は酒場の札の数で限られる。入れ子の深さの実測は下の「数」にある。

大きい境界なら示せて、この境界では示せないこと: `Commands` の手札で、酒場の Royal Carriage が2枚以上の時と、2枚以上の山の時（広げた組は `Inherit` と `Mouse` の手札だけで、これを確かめた）。コストを下げる効果（Band of Misfits の「この札より小さい」と、使用の間のコストの変化）。Way が2つ以上ある対局。Possession のターン、相手のターンの Reaction で使う Action（IN非手番）。Duration の後のターンと、2025 年の Duration の規則（ターンの終わりに場にないと効果を失う）。Buy と Night のフェイズの使用。手札が 5 枚以上の時の、より深い入れ子。

### 置いた仮定

- Way は、置いたまま使う札も含めて、Action の全部の使用に出す（ME p.3、DA p.5、AD p.7 で決まる）。ただし、Way of the Mouse が Mouse の札を使う、その使用には出さない。ユーザーは 2026-12-17 に Q-0019 に A（使えない）と答えたので、これはユーザーの答えである（`WayLegal`、Q-0019）。ME p.3 を字のとおりに取る答え B は取らない。
- Supply の Throne Room が手札の札を使う時、その札を場に残すのは Throne Room の場に残る札、つまりそれを使った Band of Misfits、Overlord、Estate である（`TRKeeps`、Q-0020）。ユーザーは 2026-12-17 に Q-0020 に B と答えたので、この仮定は今の規則と違う。エンジンは B を作り、モデルは A のままである。
- Royal Carriage の使い直しは Throne Room の規則による使用なので、Band of Misfits と Overlord は使い直すたびに選び直す（RC詳細と BM詳細 からの読み）。
- 双子の組では、Way of the Mouse が使う札は Supply にもあり、2 か 3 コインに限らない（Band of Misfits と同じ札を比べるため）。ME p.14 の「王国にない」と「2 か 3 コイン」を `TwinMouse` だけ外した。比べるのは手順で、準備の条件ではない。

## 性質

各性質を1文で、壊れた時の害とともに書く。TLC の結果は「数」の節にある。「確かめた」は、どれも下の「範囲」の境界の中でのことである。

| # | 性質（`PlayInPlace.tla` の名前） | 壊れた時の害 |
|---|---|---|
| P1 | どの使用も終わる。使用の入れ子は `MaxDepth` を超えない（`PlaysEnd`） | 1つの使用が止まらず、エンジンのフレームの積み（`STACK_CAP` 96）が溢れて止まるか、対局が終わらない |
| P2 | 場にない札は、自分の指示では動かない（`NotMovedWhenNotInPlay`） | Supply の札や脇の札が消え、山の数、Inheritance、Way of the Mouse が壊れる |
| P3 | 各使用で、指示の「この札」は、その使用の札を指す（`ThisIsThePlayedCard`） | 置いたまま使った札の「自分を廃棄」が、Band of Misfits や Estate を廃棄する（2019 年の前の規則） |
| P4 | フェイズの後に手順が場に残す札（Duration の `stay` と、それを持つ札の `keeps`、1段）は、使用の歴史だけから出典の言い方で決めた札と同じである（`StaysAsTheSourcesSay`）。歴史からの決め方: 場にある Duration で、使用の少なくとも1回が自分の指示に従った札（ME p.3、S2 p.3）。その Duration を直接使った場の札（S2 p.3、E19持続）。直接使った札が置いたまま使われた札なら、それを置いたまま使った場の札（DA p.5、BM離れ） | 札が早く捨て札に戻るか、山札の巡りから長く外れる |
| P5 | Supply の山は、そこから獲得した分だけ減る（`PileChangesOnlyByGains`） | 山が早く尽き、ゲームの終わりの判定と選べる札が変わる |
| P6 | どの決定も、合法な手だけを、合法な手を全部出す（`OfferedIsLegal`） | 規則にない手を選べるか、規則が許す手を選べない |
| P7 | 置いたまま使う札が同じなら、同じ決定で同じ結果になる。使った場の札が Band of Misfits でも Overlord でも Estate でも Way of the Mouse でも変わらない（`SameResultAnyHost`） | 同じ規則を4つの道で別々に実装し、1つだけ違う結果を出す |
| P8 | このターンの使用の数（`plays`、エンジンの `Turn::played`）は、種類ごとに、歴史の使用の項目の数と同じである。置いたまま使う札の使用も、その札の種類で1回に数える（`EveryPlayCounted`。BM例1、IN屋敷） | 使用の数を読む札（このターンに使った Action の数で働く札）が誤る |
| P9 | Estate は、Inheritance を買った手番のプレイヤーのターンにだけ使われる（`EstateOnlyInInheritorsTurn`。IN屋敷） | Inheritance のないターンに Estate を Action として使える（今のエンジンの、持ち主の印で種別を決める形） |
| P10 | 自分の指示に従った Throne Room は、選んだ札をちょうど2回使うか、何も使わない。間に山が空になっても2回目を使う（`ThroneRoomPlaysTwice`。D2 p.14、BM詳細） | 2回目の使用が抜け、効果と使用の数が減る |

P1 を保証する決まりは次の2つである。Band of Misfits、Overlord、Inheritance は Command を選べず、Inheritance を買った人のターンの Estate は Command である（DA p.5、E19表、E22命令、IN表）。そのため、置いたまま使う札は Command でなく、Supply や脇から別の札を使うことはない。別の札を使う残りの札は、どれも何かを減らす。Throne Room は手札を、Royal Carriage の呼び出しは酒場の札を、Vassal は山札を減らす（Vassal が Way of the Mouse の脇の札でも、使う札は山札から来る）。Reckless は1回の使用の中で指示を2回たどるだけで、別の使用を起こさない（DomPlunder の p.8、[turn-structure.md](../rules/turn-structure.md) の手順 7.5）。何も減らさない道は Way of the Mouse が脇の札を使う使用に Way を使うことだけで、そこに Way を出さないこと（Q-0019 の仮定 A）が止める。Vassal と Reckless についてはエンジンの札の種類を読んだ推論で、モデルには入れていない。下の変種 `LoopCommand` と `LoopMouse` は、2つの決まりのそれぞれを外すと入れ子が止まらないことを示す。

P6 について。本体のモデルでは、手順が出す手（`CmdOffered`、`RCOffered`、`WayOffered`）は、変種でない時は出典から書いた式（`CmdLegal`、`RCLegal`、`WayLegal`）そのものである。Throne Room、獲得、Action フェイズの決定は、出す手と合法な手が同じ式である。そのため本体の合格は、到達できるどの決定でもこれらの式が使われることを示すだけで、式が出典と合うことは示さない。式が出典と合うことは、カードのページの出典で確かめる。この性質の役目は2つある。カードの単位がエンジンの合法手をこれらの式と比べる時の基準になることと、今のエンジンの宣言が式と違う所を変種 `EngineFilters`、`EngineInherit`、`RcOnHost` で示すことである。

P7 の確かめ方。双子の組では、2つの対局を続けて動かす。1つ目（Band of Misfits）は自由に決め、置いたまま使う札の使用の中の決定を記録する。2つ目（別の場の札）は記録と同じ決定をする。場の札の使用が解決し終えた時の状態を、場の札を `HOST`、置いたまま使う札の場所（Supply か脇か）を `notinplay` と名前を替えて比べる。同じ決定ができなければ（記録にない手、記録の残り）違いに数える。出典が言う違いで、比べる前に名前を替えたもの: 場の札の種類（Band of Misfits、Overlord、Estate、Village）と、置いたまま使う札のある所。出典が言う違いで、この比べの外にあるもの: Band of Misfits と Overlord の選べるコストの範囲、Way of the Mouse の札が 2 か 3 コインで王国にないこと、Adventures のトークンが Estate の脇の札に働くか（Q-0022）、Way of the Mouse の札の使用に Way を出さないこと（Q-0019。双子の組は、置いたまま使う札の最初の使用で Way を使わないものだけを比べる）。

本体の合格が示すこと。性質は2つの種類に分かれる。

- 作りで成り立つ性質（P2、P3、P5、P6、P8、P9、P10）。本体の実行では、性質が読むものと規則が、手順の同じ1か所から来る。P2 は `CanMove`、P3 は `ThisFor` と、呼ぶ所ごとに `this` の横に渡す `of`、P5 は山を減らす1か所（獲得）、P6 は出す手と合法な手が同じ式（`CmdLegal`、`RCLegal`、`WayLegal` など）、P8 は使用の数と歴史の項目がどちらも使用ごとに必ず1つ足されること、P9 は Estate を使える全部の決定が `TypesNow` を読むこと、P10 は `PTRPlay` が2回まわることである。そのため合格が示すのは、どの道（Throne Room の中、Royal Carriage の使い直し、Way、3つの置いたまま使う道）もその1か所を迂回しないことである。その1か所の規則が正しいことは示さない。それは、カードのページの出典と、その1か所を変えた誤った変種が落ちることで支える。
- 振る舞いを確かめる性質（P1、P4、P7）。P1 は、手順の組み合わせを全部たどった入れ子の深さを上限と比べる（深さの実測は「数」）。P4 は、手順の記録（`stay` と `keeps`）を、手順が読まない歴史から出典の言い方で決めた札と比べる。`stay` を立てる所（`PSimple`）、`keeps` を足す所（`PTRIn`、`PRCCall`）、Clean-up の1段の判定（`MechStay`）のどれを誤らせても、歴史の側は変わらないので落ちる（変種 `HostNotKept`、`HostStays`、`KeepsTransitive`、`DurWayStays`）。P7 は、3つの道（`PCmd`、`PEst`、`PWayGo` の `call Play`）が同じ手続きに入ることを、結果の比べで確かめる。道ごとに `this` と `of` が違う（Supply か脇か）ので、手続きがそれを読んで結果を変えれば落ちる。

P4 の歴史の決め方は、手順と同じ1段の規則（Duration を直接使った札だけが残る）を書く。比べる相手が同じ規則でも、書いた所と読むものが別なので、片方の書き間違いは落ちる。両方を同じに誤ることは、この比べでは見つからない。どの性質も落とさない規則は、下の「モデルが確かめない規則と、カードの単位が足すテスト」に、カードの単位が足すエンジンのテストとともに並べた。

## 数

コマンドは [models/play-in-place/README.md](models/play-in-place/README.md) のとおりで、どれも1回の実行の出力である。TLC は 4 つのワーカー（`-workers 4`）で動かした。この機械は 16 コアで、他のエージェントと共有しているので、時間は参考の値である。負荷は各実行の終わりに `uptime` が表示した1分の平均である。

| 実行 | TLC の結論（表示した行） | 生成した状態 | 異なる状態 | 歴史を除いた異なる状態（`VIEW ProcView`） | 深さ | 反例の状態の数 | 時間（TLC の表示） | 終了コード | 負荷（終了時の1分平均） |
|---|---|---:|---:|---:|---:|---:|---|---:|---:|
| `Commands` | `Model checking completed. No error has been found.` | 24,174,431 | 22,896,458 | 16,920,307 | 125 |  | 10min 09s | 0 | 114.32 |
| `Inherit` | `Model checking completed. No error has been found.` | 343,864 | 324,050 | 267,652 | 95 |  | 07s | 0 | 110.81 |
| `Mouse` | `Model checking completed. No error has been found.` | 756,290 | 715,780 | 522,956 | 110 |  | 14s | 0 | 65.27 |
| `InheritWide` | `Model checking completed. No error has been found.` | 7,909,080 | 7,445,196 | 5,044,374 | 112 |  | 02min 31s | 0 | 75.59 |
| `MouseWide` | `Model checking completed. No error has been found.` | 21,139,376 | 19,996,136 | 10,759,405 | 132 |  | 07min 53s | 0 | 70.28 |
| `TwinEstate` | `Model checking completed. No error has been found.` | 527 | 513 | 513 | 90 |  | 00s | 0 | 67.13 |
| `TwinOverlord` | `Model checking completed. No error has been found.` | 541 | 527 | 527 | 91 |  | 00s | 0 | 65.92 |
| `TwinMouse` | `Model checking completed. No error has been found.` | 1,814 | 1,783 | 1,783 | 131 |  | 01s | 0 | 65.92 |
| `MouseReadsA` | `Model checking completed. No error has been found.` | 152 | 140 |  | 35 |  | 01s | 0 | 65.27 |
| `LoopCommand` | `Error: Invariant PlaysEnd is violated.` | 82 | 78 |  | 44 | 31 | 00s | 12 | 72.50 |
| `LoopMouse` | `Error: Invariant PlaysEnd is violated.` | 132 | 124 |  | 44 | 22 | 00s | 12 | 72.50 |
| `MovesInPlace` | `Error: Invariant NotMovedWhenNotInPlay is violated.` | 34 | 31 |  | 22 | 13 | 00s | 12 | 70.28 |
| `ThisIsHost` | `Error: Invariant ThisIsThePlayedCard is violated.` | 18 | 16 |  | 13 | 13 | 00s | 12 | 67.13 |
| `HostNotKept` | `Error: Invariant StaysAsTheSourcesSay is violated.` | 72 | 68 |  | 42 | 42 | 00s | 12 | 112.53 |
| `HostStays` | `Error: Invariant StaysAsTheSourcesSay is violated.` | 27 | 25 |  | 22 | 22 | 00s | 12 | 112.53 |
| `KeepsTransitive` | `Error: Invariant StaysAsTheSourcesSay is violated.` | 623 | 602 |  | 71 | 63 | 00s | 12 | 75.59 |
| `DurWayStays` | `Error: Invariant StaysAsTheSourcesSay is violated.` | 195 | 188 |  | 36 | 20 | 00s | 12 | 114.32 |
| `ChargePile` | `Error: Invariant PileChangesOnlyByGains is violated.` | 13 | 11 |  | 8 | 8 | 01s | 12 | 78.22 |
| `EngineFilters` | `Error: Invariant OfferedIsLegal is violated.` | 13 | 11 |  | 8 | 8 | 00s | 12 | 114.32 |
| `EngineInherit` | `Error: Invariant OfferedIsLegal is violated by the initial state:` | 表示なし | 表示なし |  | 表示なし | 1 | 00s | 12 | 112.53 |
| `RcOnHost` | `Error: Invariant OfferedIsLegal is violated.` | 20 | 18 |  | 15 | 15 | 00s | 12 | 67.13 |
| `OldEstate` | `Error: Invariant SameResultAnyHost is violated.` | 28 | 28 |  | 28 | 28 | 00s | 12 | 70.28 |
| `OverlordBecomes` | `Error: Invariant SameResultAnyHost is violated.` | 29 | 29 |  | 29 | 29 | 00s | 12 | 70.28 |
| `CountOnce` | `Error: Invariant EveryPlayCounted is violated.` | 42 | 40 |  | 22 | 22 | 00s | 12 | 114.32 |
| `EstateAnyTurn` | `Error: Invariant EstateOnlyInInheritorsTurn is violated.` | 30 | 27 |  | 16 | 7 | 00s | 12 | 112.53 |
| `SkipAfterEmpty` | `Error: Invariant ThroneRoomPlaysTwice is violated.` | 68 | 64 |  | 33 | 33 | 00s | 12 | 67.13 |
| `MouseReadsB` | `Error: Invariant ReadsAtMostThreePlays is violated.` | 1,000 | 974 |  | 44 | 29 | 00s | 12 | 65.27 |

- 実行は head `7c9c7b2` のモデルのファイルを `git archive` で取り出した、作業ツリーの外の写しで行った（README の繰り返しに、各実行の後の `uptime` を足し、`$out` を消せる場所に置いた。それ以外は README のとおり）。全体は `total_seconds=1282`。本体と双子の組と広げた組の 8 つと `MouseReadsA` は `No error has been found` を表示し、変種の 17 と `MouseReadsB` は狙った性質の `is violated` を表示した。最も長いのは `Commands`（10min 09s）である。この機械はこの間、他のエージェントの仕事で負荷が 65 から 114 あり、時間は前の版（負荷 10 前後）より長い。
- 反例を出す実行の状態の数は、4 つのワーカーの順で実行ごとに少し変わる（`DurWayStays` は別の実行で 185、`KeepsTransitive` は 598、`MouseReadsB` は 1,037 だった）。反例の状態の数（TLC が表示した `State N:` の数）も同じ。
- 歴史（`log`、`open`）を足したので、本体と広げた組の「異なる状態」は増えた（`Commands` は 16,920,307 から 22,896,458）。同じ手順の状態に、違う歴史で届く道があるからである。歴史は手順が読まないので、手順の動きは変わらないはずである。それを、歴史を除いた見方 `ProcView`（`PlayInPlace.tla` の末尾。手順の変数と積みの全部）で同じ8つを動かして確かめた（README の `VIEW ProcView` の繰り返し、各1回）。8つとも「異なる状態」と深さが、歴史を足す前の数（上の表の右の列。前の版の表と同じ）とちょうど同じだった。たとえば `Commands` は `17884571 states generated, 16920307 distinct states found`、深さ 125。双子の組は歴史を足しても数が変わらない。
- 双子でない実行の「深さ」は TLC の状態の列の深さで、使用の入れ子の深さではない。入れ子の深さは、`MaxDepth` だけを替えた設定（README の繰り返し）で測った。`Inherit` と `Mouse` は `MaxDepth = 4` で `PlaysEnd` が落ち、5 で通った（5 の異なる状態は 324,050 と 715,780 で、`MaxDepth = 8` の時と同じ）。`Commands` は 5 で落ち（9,769 状態）、6 で通った（22,896,458 状態、`Finished in 08min 51s`）。どれも上限の 8 より浅く、前の版の 6、5、5 と同じである。
- 構文: `tla2sany.SANY MC.tla` は終了コード 0 で、出力の `grep -c -i -E 'warning|error'` は 0 だった。

## 誤った変種

各変種は、1つの決まりをわざと誤らせた `.cfg` で、狙った性質だけを確かめる。どれも TLC が反例を出した（下の数は「数」の節の実行のもの）。各項目は、設定、外した決まり、落ちた性質と反例の状態の数、反例を使用の列に言い直したもの、の順である。

1. `LoopCommand.cfg`。Band of Misfits と Inheritance の Command の制限を外した（`noCommandRestriction`。この変種だけ、Estate トークンの下に Band of Misfits を置ける）。`PlaysEnd` が落ちた（31 状態）。手番のプレイヤーは Inheritance を買っている。手札の Estate を使う。Estate は脇の Band of Misfits を置いたまま使う。Band of Misfits は Supply の Estate の山（このターンは Command の Action で 2 コイン）を選び、置いたまま使う。その Estate がまた脇の Band of Misfits を使う。使用の列は Estate、Band of Misfits、Estate、Band of Misfits、Estate、Band of Misfits で、入れ子が `MaxDepth` の 6 を超えた。どこにも止まる理由がない。
2. `LoopMouse.cfg`。Way of the Mouse の札の使用にも Way を出す（`wayOnMouseCard`。Q-0019 の答え B）。`PlaysEnd` が落ちた（22 状態）。手札の Village を使い、Way of the Mouse を選ぶ。脇の `Exp` を使う。その使用でまた Way of the Mouse を選び、脇の `Exp` をまた使う。使用の列は Village、`Exp`、`Exp`、`Exp`、`Exp`、`Exp` で、入れ子が 6 を超えた。プレイヤーが選び続ける限り止まらない。
3. `MovesInPlace.cfg`。置いたまま使う札も自分の指示で動ける（`inPlaceMoves`）。`NotMovedWhenNotInPlay` が落ちた（13 状態）。手札の Band of Misfits を使い、Supply の `Exp` を選ぶ。`Exp` の「自分を廃棄」が、Supply の `Exp` を廃棄置き場に動かし、+2 コインを与えた。`Exp` の山は 1 枚から 0 枚になり、廃棄置き場に `Exp` がある。
4. `ThisIsHost.cfg`。置いたまま使う札の「この札」が場の札を指す（`thisIsHost`。2019 年の前の Overlord の規則と同じ形）。`ThisIsThePlayedCard` が落ちた（13 状態）。Band of Misfits で Supply の `Exp` を使う。`Exp` の「自分を廃棄」が Band of Misfits を廃棄し、+2 コインを与えた。Supply の `Exp` は残る。
5. `HostNotKept.cfg`。Supply の Throne Room が、使った札の `keeps` に自分の場の札を入れない（`hostNotKept`）。`StaysAsTheSourcesSay` が落ちた（42 状態）。手札の Band of Misfits を使い、Supply の Throne Room を選ぶ。Throne Room は手札の Duration を2回使う。フェイズを終えると、Duration は場に残り、出典の言い方では Duration を（Supply の Throne Room を通して）直接使った Band of Misfits も残る。手順の記録では Duration だけが残り、Band of Misfits は捨て札に戻る。
6. `ChargePile.cfg`。置いたまま使うと、札を山から取る（`chargePile`）。`PileChangesOnlyByGains` が落ちた（8 状態）。手札の Band of Misfits を使い、Supply の Village を選んだ所で、獲得はないのに Village の山が 1 枚から 0 枚になった。
7. `EngineFilters.cfg`。Band of Misfits と Overlord の合法手の式を、`origin/main` の `engine/src/cards/` の宣言どおりにした（`engineFilters`）。`OfferedIsLegal` が落ちた（8 状態）。手札の Overlord を使う。宣言の式（Action で 5 コイン以下）は Band of Misfits、Village、Throne Room の山を出し、出典の式は Village と Throne Room だけを出す（Band of Misfits は Command）。
8. `EngineInherit.cfg`。同じ変種で、Inheritance の式を見る。`OfferedIsLegal` が最初の状態で落ちた。Supply が Duration と Village の時、宣言の式（勝利点でない Action で 4 コイン以下）は Duration を含み、出典の式（Command でも Duration でもない）は含まない。この実行は2つの式（`InhEngine` と `InhLegal`）を比べるだけで、振る舞いは確かめていない。モデルに Inheritance を買う決定はない（`OfferedIsLegal` の2つ目の項が、変種 `engineFilters` の時だけ2つの式の等しさを見る）。
9. `RcOnHost.cfg`。置いたまま使う札の使用の解決の後に、場の札を的に Royal Carriage を出す（`rcOnHost`。今の `EngineFrame::Resolved` の形）。`OfferedIsLegal` が落ちた（15 状態）。手札の Band of Misfits を使い、Supply の Village を置いたまま使う。Village の使用の解決の直後に、Royal Carriage を呼ぶ手が出た。出典では、Village は場にないので呼べず、合法な手は「呼ばない」だけである。
10. `OldEstate.cfg`。Estate が脇の札の指示を自分としてたどる（`estateOldRule`。AD p.17 と、Inheritance の単位より前の `Step::Play` の `inherited_by` の形。その単位が `inherited_by` を消した）。`SameResultAnyHost` が落ちた（28 状態）。1つ目の対局は、Band of Misfits で Supply の `Exp` を使う。使用は Band of Misfits と `Exp` の2回で、`Exp` の廃棄は失敗し、コインは 0、廃棄置き場は空。2つ目の対局は、Estate が `Exp` の指示を自分としてたどる。使用は Estate の1回で、Estate が廃棄され、+2 コイン。比べた状態が違う。
11. `OverlordBecomes.cfg`。Overlord が選んだ札に「なる」（`overlordBecomes`。EM p.10 と、今の `Step::Become` の形）。`SameResultAnyHost` が落ちた（29 状態）。10 と同じ形で、2つ目の対局では Overlord が廃棄され、使用は Overlord の1回、+2 コイン。
12. `HostStays.cfg`（レビューの V1）。置いたまま使った札が Duration でないのに、場の札を残す（`hostStays`。`PSimple` の Village の所で場の札の `stay` を立てる）。`StaysAsTheSourcesSay` が落ちた（22 状態）。手札の Band of Misfits で Supply の Village を使う。手順は Band of Misfits を残す。歴史では、Duration を使った使用がないので何も残らない（DA p.5、BM離れ）。
13. `KeepsTransitive.cfg`（レビューの V1b）。Clean-up が `keeps` を2段たどる（`keepsTransitive`）。`StaysAsTheSourcesSay` が落ちた（63 状態）。手札の Band of Misfits で Supply の Throne Room を使い、その Throne Room が手札の Throne Room を2回使い、2回目が手札の Duration を2回使う。歴史では、Duration と、それを直接使った手札の Throne Room が残り、Band of Misfits は残らない（置いたまま使った Throne Room は Duration を直接使っていない。E19持続 の最後の段落）。2段たどる手順は Band of Misfits も残す。
14. `DurWayStays.cfg`（レビューの V9）。使用が全部 Way を使った Duration を残す（`durWayStays`。`PWayGo` で `stay` を立てる）。`StaysAsTheSourcesSay` が落ちた（20 状態）。手札の Duration を使い、Way of the Mouse を選んで脇の `Exp` を使う。手順は Duration を残す。歴史では、Duration の使用に自分の指示に従ったものがないので残らない（ME p.3）。
15. `CountOnce.cfg`（レビューの V3）。置いたまま使う札の使用を数えない（`countOnce`。`PCount` の条件）。`EveryPlayCounted` が落ちた（22 状態）。手札の Band of Misfits で Supply の Village を使う。使用の数は Band of Misfits の1回で、歴史は Band of Misfits と Village の2回（BM例1）。
16. `EstateAnyTurn.cfg`（レビューの V6）。手番のプレイヤーが Inheritance を買っていなくても、Estate が Command の Action になる（`estateAnyTurn`。`TypesNow`）。`EstateOnlyInInheritorsTurn` が落ちた（7 状態）。手札の Estate を Action として使い、脇の Village を使う（IN屋敷 では、Estate が Action になるのは Inheritance を買った人のターンだけ）。モデルにプレイヤーは1人なので、「別のプレイヤーのターン」は、手番のプレイヤーが買っていないことで表す。
17. `SkipAfterEmpty.cfg`（レビューの V8）。Throne Room で Band of Misfits を使う時、1回目の後に山が空なら2回目を飛ばす（`skipAfterEmpty`。`PTRPlay` の条件）。`ThroneRoomPlaysTwice` が落ちた（33 状態）。手札の Throne Room で手札の Band of Misfits を使う。1回目に Supply の `Arm` を選び、`Arm` が `Arm` を獲得して山が空になる。2回目の Band of Misfits の使用がない。出典では2回目も使い、空でない山から選び直す（D2 p.14、BM詳細。選べる札がなければ何もしない）。

Q-0019 の2つの答えの比べ（誤った変種ではない）:

- `MouseReadsA.cfg`。答え A（モデルの仮定）。手札 Village と `Cns`、脇の札 `Exp`、Action 1。`Cns` が読む使用の数は 3 以下（`ReadsAtMostThreePlays`、`MC.tla`）で、`No error has been found`。
- `MouseReadsB.cfg`。答え B（`wayOnMouseCard`）。同じ値で `ReadsAtMostThreePlays` が落ちた（29 状態）。使用の列は Village、`Exp`、`Exp`、`Cns` で、`Cns` は 4 を読む。`Exp` の指示に従った記録（`evs` の `move`）は1回だけで、1回目の `Exp` の使用は Way を使った。この比べが示すのは、B で A に届かない結果があることと、その違いが使用の数であることである（Q-0019）。

## 通った時に言えること

上の境界の中で、10 の性質は全部の到達できる状態で成り立った（P4 は双子でない実行で、P7 は双子の実行で確かめる）。作りで成り立つ性質の合格の意味は、上の「本体の合格が示すこと」のとおりで、規則の中身は示さない。言えるのは、この境界の中のこのモデルについてだけである。モデルはエンジンの写しではなく、エンジンの形に合わせた設計である。性質がエンジンで成り立つかは、カードの単位が下の「コードがすべきこと」のテストで確かめる。境界の外（上の「範囲」）で起きることは、このモデルからは何も言えない。

## コードがすべきこと

読んだエンジンの宣言は `origin/main` の `2c6bfee` のものである。カードの単位がこの表を使う時、宣言がそれより後に変わっていれば、表の行を読み直す。

### モデルの動作からエンジンの手順へ

| モデル | エンジン（`origin/main` の宣言） | カードの単位がすること |
|---|---|---|
| `Act`、`ActGo`（手札から使う） | `ActionPhase`、`Step::Play { from: Loc::Hand }` | そのまま |
| `PCount` | `plan_play` の `Turn::played.bump` | 置いたまま使う札の使用でも、その札の種類で数える（単位 2 で作った: `Step::PlaySupply` が `plan_play` に Supply の札の種類を渡す） |
| `PWay`、`PWayGo` | `EngineFrame::ChooseWay`、`ChooseWay::resume`（`todo!()`）、`Impl::way`、Mouse の `play_aside` | `resume` を書き、`WayLegal` の決まり（Q-0019）で Way を出す |
| `PCmd`、`PCmdGo` | Band of Misfits と Overlord の `Choose::allows`、`Plan::play_supply`、`Step::PlaySupply`（`todo!()`） | 両方とも Command と Duration を除く（下の表）。Overlord も `play_supply` を使う |
| `PEst` | Estate の `PLAY` が `Plan::play_aside(me, card)` を書き、`Step::PlayAside { me, card }` が使ったプレイヤーの脇の札を `This::Aside` で置いたまま使う（Inheritance の単位。前の `State::inherited_by` は消した） | そのまま |
| `PTR`、`PTRIn`、`PTRCall` | `ThroneRoom::Choose::resume`、`Plan::play(.., Some(me), 2)`、`Step::Play { by }` | そのまま。置いたまま使う Throne Room の `me.host` は、それを使った場の札である |
| `PArm` | `Plan::gain`、`Step::Gain` | そのまま |
| `PSimple` の自分を動かす指示 | `Step::ToTavern(me)` は、単位 1（PR 27）から `me.this` を読み、`This::InPlay(r)` の記録 `r` だけを動かす。記録が場を離れていれば何もしない。`This::Supply`、`This::Aside` でも何もしない（`moved: 0`） | Band of Misfits の `Me` に `This::Supply` を作る。ほかの自分を動かす動詞も同じ決まりで書く（下の 4） |
| `PRC`、`PRCWin`、`PRCGo`、`PRCCall` | `EngineFrame::Resolved` が `me.host` の札で `ActionResolved` の窓を開く。呼ぶことは、窓が酒場マットの札を選んだ時に `turn::fire` が `call` で行う（マットから場へ出し、呼んだ札の記録を `Fired::me` に入れる。単位 1、PR 27。呼ぶための `Step` はない）。その後で Royal Carriage のトリガー `call` が動き、`Plan::replay`、`Step::Replay` に進む。`Step::Replay` は、的の `keeps` に呼んだ札を足してから、`Resolved` を作らずに的を1回使う。使い直しは的の `ActionResolved` の窓の中で動き、窓は終わった後にもう一度開いて次の呼び出しを出す（単位 3、PR 32） | そのまま。窓は `me.this` が場の札で、その札がまだ場にある時だけ開く（単位 2 で `EngineFrame::Resolved` をそう直した） |
| Clean-up の判定（`MechStay`） | `Zones::staying`（`keeps` と保留効果の `hosts`、1段） | そのまま |

### モデルの変数からエンジンの状態へ

| モデル | エンジン |
|---|---|
| `hand`、`sup`、`trash`、`deck` | `Zones` の各区画（`Counts`、山札の位置） |
| `tav` | `Loc::Tavern` |
| `aside`、`inh`、`mc` | 長く脇に置く記録（`Move::Inherit`、Mouse の準備）と `Tokens::inherited`。記録は誰のどの札かを持つ |
| `recs`（種類、場にあるか、`stay`、`keeps`） | 場の記録（`Played::keeps`、保留効果の `hosts`） |
| `coins`、`acts` | `Turn::coins`、`Turn::actions` |
| `plays` | `Turn::played`（種類ごとの数。順は持たない） |
| `evs` の `this` と `of` | `Me::this` と、札がある所。モデルの写し |
| `log`、`open` | モデルの写し（使用の歴史）。エンジンにはない。テストは、使った札の列を期待の側に書いて同じ比べをする |
| `offer` | 止まった決定の合法手（`State::legal`） |
| `Inheritor` | 手番のプレイヤーの `Tokens::inherited` |
| `stack` | フレームの積み |

### 性質からエンジンのテストへ

| # | カードの単位が足すテストか全部の探索 |
|---|---|
| P1 | 単位 2 が Band of Misfits の分を足した: `band_of_misfits.rs` の `explore_the_play_in_place`（下の「全部の探索の範囲と鍵」を Band of Misfits、Throne Room、Village、Caravan、Workshop、Ratcatcher に絞り、状態を併せない。P5 と P6 も同じテストが見る）。単体: Inheritance を買った人のターンに、Band of Misfits と Overlord の合法手に Estate の山が出ない。Way of the Mouse の札の使用に Way の決定が出ない（Q-0019 の答えに合わせる）。全部の探索: 下の範囲で、どの `step` も決定か終わりを返し、フレームの積みが準備の `stack_bound` を超えない |
| P2 | 単体: Band of Misfits で Supply の Ratcatcher を使う（単位 2）。Ratcatcher は Supply に残り、Band of Misfits は場に残り、酒場マットは変わらない。Overlord で Supply の Royal Carriage を使っても同じ（単位 4）。Estate と Way of the Mouse の脇の札でも同じ（脇の記録が残る。単位 5） |
| P3 | 同じテストで、場の札（Overlord、Estate、Way に使った札）が動かないことを見る |
| P4 | 単体: Band of Misfits で Supply の Throne Room を使い、手札の Caravan を2回使う。Clean-up で Caravan が残り、Band of Misfits は捨て札になり、次のターンの始めに 1 枚だけ引く（Q-0020 の答え B と E25持続 の読み。単位 2 の `a_supply_throne_room_s_second_caravan_play_is_lost_and_band_of_misfits_leaves`）。Royal Carriage で Caravan を使い直すと、Royal Carriage も残る。下の T1、T2、T3 |
| P5 | 全部の探索で、各状態の Supply の山の数が、最初の数から獲得した数を引いたものに等しい |
| P6 | 全部の探索で、各決定の合法手（`State::legal`）を、この文書の式（`CmdLegal`、`TRLegal`、`RCLegal`、`WayLegal`、Inheritance の `InhLegal`）と比べる |
| P7 | 単体の組: 同じ札を、Band of Misfits、Overlord、Estate、Way of the Mouse で、同じ答えの列で使い、区画と数を、場の札の名前を替えて比べる（`selfcheck::kit::Game`） |
| P8 | 下の T5 |
| P9 | 単体: Inheritance を買っていないプレイヤーのターンに、手札の Estate は Action の決定に出ない。買ったプレイヤーのターンには、相手の Estate も Command の Action である（IN屋敷）。Inheritance の単位で、種別を手番のプレイヤーの購入で決める形にした（テスト `estates_are_actions_only_in_the_buyer_s_turns`） |
| P10 | 下の T4、T6 |

### モデルが確かめない規則と、カードの単位が足すテスト

どの性質も落とさない規則を並べる。レビューの変種を今のモデルで動かして確かめた（下の数）。どれも、規則が手順の1か所に書いてあり、それを変えても性質の読むものが一緒に変わる。カードの単位は次のテストを足す。どのテストも、その札が準備で受け入れられてから書ける。今は `Kingdom::from_names` が Overlord、Royal Carriage、Way of the Mouse、Inheritance を `NotRunYet` で断る（`engine/src/setup.rs` の `check`。断ることを確かめるテストが同じファイルにある）。Ratcatcher は単位 1 で、Band of Misfits は単位 2 で受け入れた。

| # | 規則（出典） | モデルで | テストの名前、使う札、期待 | 単位 |
|---|---|---|---|---|
| T1 | 置いたまま使った札が Duration でなければ、場の札は使ったターンの Clean-up で捨てる（DA p.5、BM離れ） | P4（変種 `HostStays` が落ちる） | `band_of_misfits_on_a_supply_village_leaves_play_at_clean_up`: 手札の Band of Misfits で Supply の Village を使う。Clean-up の後、Band of Misfits は捨て札にあり、場は空 | 2 |
| T2 | 使用が全部 Way を使った Duration は、使ったターンの Clean-up で捨てる（ME p.3） | P4（変種 `DurWayStays` が落ちる） | `caravan_played_only_with_way_of_the_mouse_leaves_play`: Way of the Mouse のある対局で、手札の Caravan を使い、Way を選ぶ。Clean-up の後、Caravan は捨て札にある。Throne Room で2回使い、1回だけ Way を選ぶと、Caravan と Throne Room は残る | 5 |
| T3 | Duration を直接使っていない Throne Room と場の札は残らない（E19持続 の最後の段落） | P4（変種 `KeepsTransitive` が落ちる） | `outer_band_of_misfits_leaves_when_its_throne_room_played_no_duration`: 手札の Band of Misfits で Supply の Throne Room を使い、手札の Throne Room を2回使い、その1回で手札の Caravan を2回使う。Clean-up の後、Caravan と手札の Throne Room が残り、Band of Misfits は捨て札にある | 2 |
| T4 | Throne Room で Band of Misfits を使うと、使うたびに選び、2回目の決定も合法な手を全部出す（BM詳細、D2 p.14） | どの性質も落ちない（レビューの V2: `No error has been found`、209 状態） | `throne_room_on_band_of_misfits_asks_for_each_play`: 手札の Throne Room で手札の Band of Misfits を使う。選ぶ決定が2回あり、2回目の合法な手は1回目の後の Supply から作った全部である。1回目に Village、2回目に Workshop を選べる | 2 |
| T5 | 置いたまま使う札の使用も、その札の種類で1回に数える（BM例1、IN屋敷） | P8（変種 `CountOnce` が落ちる） | `a_play_in_place_counts_as_a_play_of_its_card`: 手札の Band of Misfits で Supply の Village を使う。`Turn::played` は Band of Misfits 1、Village 1 | 2 |
| T6 | 1回目の使用で山が空になっても、Throne Room は2回目を使う（D2 p.14、BM詳細。空の山は選べない） | P10（変種 `SkipAfterEmpty` が落ちる） | `second_band_of_misfits_play_happens_after_a_pile_empties`: 手札の Throne Room で手札の Band of Misfits を使い、1回目に Supply の Workshop を選び、Workshop で Workshop の山の最後の1枚を獲得する。2回目の選ぶ決定があり、Workshop の山は出ない | 2 |
| T7 | Estate は Inheritance を買った手番のプレイヤーのターンにだけ Action（IN屋敷） | P9（変種 `EstateAnyTurn` が落ちる） | `estates_are_actions_only_in_the_buyer_s_turns`（Inheritance の単位で書いた）: 上の P9 の行 | 5 |
| T8 | 置いたまま使う札の使用にも Way を出す（ME p.3、DA p.5、AD p.7） | どの性質も落ちない（レビューの V7b。`WayLegal` を変えると P6 の両側が変わる） | `way_is_offered_on_a_play_in_place`: Way of the Mouse のある対局で、手札の Band of Misfits で Supply の Village を使う。Village の使用で Way を使うかの決定が出る。Inheritance の Estate が使う脇の札の使用でも同じ。Way のある対局は単位 5 まで作れないので、Band of Misfits の分も単位 5 に移した。単位 2 は、置いたまま使う使用を手から使う使用と同じ `plan_play` に通し、Way の決定がそこで出るようにした | 5 |
| T9 | コストに Debt か Potion がある札は、「この札より小さい」にも「5 コイン以下」にも「4 コイン以下」にも入らない（EM p.4、Dominion-Alchemy-Rules p.2、BM詳細、OL詳細、IN詳細） | どの性質も落ちない（Debt を比べから外したレビューの V5b、Potion を比べから外したこの単位の実行: 下の数） | `debt_and_potion_costs_are_never_cheap_enough`: 今のエンジンの札では確かめられない。準備で受け入れた札に、コストに Debt か Potion がある Command でない Action で 5 コイン以下の札がない（Overlord は Command で先に外れる。Possession は 6 コイン）。そうした札が受け入れられるまでは、`Choose::allows` に作ったコストを渡す単体のテストにし、札が入った単位が札でのテストに替える。単位 2 は Band of Misfits の比べを関数 `eligible` に出し、作ったコストで確かめた（`debt_and_potion_costs_are_never_cheap_enough`） | 2、4、5 |

数の測り方: レビューの変種の編集（PR 25 のレビューの作業場所にあるスクリプト。リポジトリには入れない）を、この単位のモデルの写しに当てて翻訳し直し、変種ごとに TLC を1回動かした。性質は P1 から P6 と P8 から P10、双子の値では P7 も。レビューの V2 は `No error has been found`、209 状態（その値で、2回とも違う札を選ぶ列に届かないことを、届く元のモデルと比べた: 元は `W_TwoDifferentPicks` が落ち、変種は通る）。V5b は 9,554 状態で通り、その値で Overlord を獲得する列に届く（`W_NoOverlordGained` が落ちる）。Potion を比べから外した実行は、手札 Band of Misfits、Supply に `Pot` と `Vil` で、40 状態で通り、Band of Misfits が `Pot` を使う列に届く（`W_NoPotPlayed` が落ちる。元のモデルでは通る）。V7b は、`Mouse` の値で 273,974 状態、`TwinMouse` の値で 1,783 状態で通る。手札 Band of Misfits と Supply の Village の値で、変種は置いたまま使った Village に Way を使う列に届かず（`W_WayOnInPlace` が 40 状態で通る）、元のモデルは届く（43 状態で落ちる）。

全部の探索の範囲と鍵。最初の検証（[formal-verification.md](formal-verification.md)）と同じく、本物の `State` を節点にし、1つの遷移を1つの答えにする。範囲は、2人戦、王国に Band of Misfits、Overlord、Throne Room、Royal Carriage、Village、Caravan、Workshop、Ratcatcher、Way of the Mouse（脇の札は Village か Ratcatcher）、Inheritance を買った状態（脇の札は Village、Workshop、Throne Room のどれか）、手札 3 枚と Action 2、各山 1 枚。鍵は、各区画の種類ごとの数、場の記録（種類、`keeps`、場にあるか）、長く脇に置く記録、`Turn` の Action とコインと使用の数、スタックのフレームの種類の列である。最初の検証で学んだとおり、手で置く部分（手札、山の数）を鍵の外に置くなら、通った時に言えることはその部分を読まないコードについてだけになる。その部分を書く。

### 今の宣言では表せない規則（カードの単位が消すか形を変える）

この単位の主な結果である。どれも `origin/main` の宣言を読んだもので、動かしていない。

1. `Step::Become`、`Plan::become_card`、`State::acting_as`、`Zones::act_as`: Overlord が選んだ札に「なる」規則は 2019 年に消えた（E19表、OL表）。今の Overlord は `play_supply` を使う。消してよい。変種 `OverlordBecomes` は、この形で Overlord が自分を廃棄し、使用の数が1つ少なくなることを示す。 単位 4 で、この4つと `Played::acts_as` を消し、Overlord を `play_supply` に移した（[engine-architecture.md](engine-architecture.md) の「Overlord と Debt の単位」）。
2. `Step::Play` の `inherited_by`、`State::behavior_of(Estate, Whose::Player(owner))`、`types_of(Estate, Whose::Player(owner))`: AD p.17 の旧い規則（持ち主の Estate が脇の札の種別と能力を得る）を実装している。今は、Inheritance を買った人のターンに、誰の Estate でもどこにあっても Command の Action で、使うと Estate の使用と脇の札の使用の2回になり、脇の札の「この札」は脇の札である（IN屋敷、IN表）。種別は手番のプレイヤーで決まり、Estate の持ち主では決まらない。[turn-structure.md](../rules/turn-structure.md) の W3（Estate が受け継いだ札のトリガーを持つ）、7.5（Estate が受け継いだ札の指示をたどる）、10.2（Duration かどうかを受け継いだ札で判断する）も旧い規則で、直す必要があった（このモデルの単位はそのファイルを変えなかった）。変種 `OldEstate` は、この形で Estate が自分を廃棄し、使用の数が1つ少なくなることを示す。 Inheritance の単位で、`inherited_by`、`behavior_of`、`Whose` を消し、`types_of(slot)` が手番のプレイヤーの購入で Estate に Action と Command を足す形にした。turn-structure の W3、7.5、10.2 も直した。
3. `This::Aside` は、どの脇の札かを持たない。Way of the Mouse の札と、各プレイヤーの Inheritance の札があるので、長く脇に置く記録を名指す形（たとえば `This::Aside(記録)`）が要る。`Step::PlayAside { me }` も同じ。 Inheritance の単位で、`Step::PlayAside { me, card }` が脇の札の種類を持つ形にした。`This::Aside` は記録を名指さないが、使用の `Me::card` がその種類を持ち、脇の札は動かないので、記録を名指す必要はなかった。
4. 自分を動かす指示。`origin/main` の `Step::ToTavern(me)` は `me.host` を動かし、Overlord が Supply の Royal Carriage を使うと、Overlord が酒場マットへ動く。変種 `ThisIsHost` が害を示す。単位 1（PR 27）が `Step::ToTavern(me)` を `me.this` を読む形に変えた。`This::InPlay(r)` の記録 `r` だけを動かし、記録が場を離れていれば、場に同じ種類の別の札があっても何もしない。`This::Supply` と `This::Aside` でも何もしない。単位 2 に残るのは、Band of Misfits の `Me` に `This::Supply(card)` を作ること（そうすれば、置いたまま使った Ratcatcher は何も動かさない）と、後の単位が足す自分を動かす動詞（自分の廃棄、山へ戻す、山札へ置く、脇に置く）を同じ決まりで書くことである。
5. `EngineFrame::Resolved` と `About::Play(me.host)`: 置いたまま使う札の使用が解決した時、`me.host` は場の札（Band of Misfits）なので、`ActionResolved` の窓が開き、Royal Carriage が場の札を早すぎる時に使い直せてしまう。変種 `RcOnHost` が示す。同じく `Played` の窓と `Fired::play`（`PlayId`）は場の記録でしか使用を名指せないので、置いたまま使う札の使用を「その札の種類の、場にない使用」として名指す形が要る（Merchant のような「使った時」の効果が、Band of Misfits でなく使った札を見るため）。
6. 合法手の式: Band of Misfits の `allows` に Duration の除外がない。Overlord の `allows` に Command と Duration の除外がない。Inheritance の `allows` は「勝利点でない」で、今の「Command でも Duration でもない」（勝利点の Action は選べる）と違う（E25表、IN詳細）。変種 `EngineFilters` と `EngineInherit` が示す。 単位 2 が Band of Misfits の除外を、単位 4 が Overlord の Command と Duration の除外（`overlord.rs` の `eligible`）を足した。Inheritance の分は Inheritance の単位で足した（`inheritance.rs` の `Choose::allows`）。
7. `BuyAnswer::PayDebt`: Debt を返すのが購入の答えだけにある。2024 年の規則では自分のターンならいつでも返せる（E24負債）。どの決定に返す手を足すかは Q-0021。[turn-structure.md](../rules/turn-structure.md) の手順 6（Debt を返すのは購入の決定の中だけ）も旧い規則で、直す必要がある。 単位 4 で `BuyAnswer::PayDebt` を消し、手番のプレイヤーのどの決定でも返す手（`Choice::PAY_DEBT`、モード 7）を出す形にした（Q-0021 の答え B、`turn::offers_debt`）。turn-structure の手順 6 も直した。
表せるが、説明が足りないもの: `Me::host` の説明（`card.rs`）は、Band of Misfits が後の効果を持つのは旧い文面の時だけと書く。それは正しいが、Supply の Throne Room が手札の Duration を使う時の扱いを書いていなかった。この文書を書いた時は、Band of Misfits が Duration の `keeps` に入って場に残ると置いた（Q-0020 の仮定 A）。ユーザーが B と答えたので、単位 2 は、Band of Misfits が `keeps` に入らず、そのターンに捨て札になると説明を書き直した。

### 使われ始める `#[expect(dead_code)]` の項目

`origin/main` の `13d174f` には 23 項目ある。単位 2 は `This::Supply` を使い始め、21 項目になった（単位 2 の作業ツリーで `grep -rn -B1 'dead_code' engine/src | grep -c 'expect('` が `21` を表示した）。`git grep -n -B1 'dead_code' 13d174f -- engine/src | grep -c 'expect('` が `23` を表示した。22 項目は `#[expect(dead_code, ...)]` で、`turn.rs` の `Step::Call` だけは `#[cfg_attr(not(test), expect(dead_code, ...))]` である。単位 1 は `Step::Call` を使い始めずに消し（呼ぶことは `turn::fire` に入れた）、22 項目になった（単位 1 の作業ツリーで `grep -rn -B1 'dead_code' engine/src | grep -c 'expect('` が `22` を表示した）。`card.rs` の `step_index` は `#[allow(dead_code)]` なので数えない。PR 24 の head `1aaedd7` にあった `Steps::planned`、`Observation::public`、`Zones::deck_empty` は、PR 24 の最後の回で `#[cfg(test)]` になり、この数に入らない。

この群の単位が使い始めるもの（単位 1 の前は 6 項目、単位 2 の後は 4 項目。どの単位かは下の「単位の切り方」）:

- `turn.rs` の `Step::Call`（Reserve の札を呼ぶ）。単位 1 で使い始めずに消した。
- `card.rs` の `This::Supply`（Band of Misfits と Overlord が Supply の札を使う）。単位 2 で使い始めた。
- `card.rs` の `This::Aside`（上の 3 のとおり形を変える）、`Impl::way`（Way の選択）、`Impl::buy` と `decision.rs` の `Place::Buyable`（Inheritance を Event として買う）。

この群の単位が消すもの（2 項目）: `state.rs` の `State::acting_as` と `zones.rs` の `Zones::act_as`（上の 1）。 単位 4 で消した。

残りの 15 項目は、この群では使わない: `card.rs` の `Live::InPlay`、`receive_hex`、`CardFrame`、`Impl::id`、`Impl::has_play`、`Impl::receive`、`Impl::keep_until_cleanup`、`Impl::companions`、`decision.rs` の `Among::from`、`ids.rs` の `Hex::id`、`StateCard::card_bits`、`mod table`、`state.rs` の `State::whose`、`zones.rs` の `PileOrder::Runs` と `PileOrder::Shuffled`。

## 誰が何を知るか

| 決定、区画、印 | 誰が見るか | 決めるプレイヤーの観測に要るもの | 出典 |
|---|---|---|---|
| Band of Misfits、Overlord が選ぶ山 | 両方。選んだ札の使用は表向きで、Supply は公開 | Supply の各山の一番上の札と枚数、コスト、このターンの Estate の種別（手番のプレイヤーが Inheritance を買ったか）、自分の手札（選んだ札が Throne Room なら） | AD p.7（使うことは表向きに出して従うこと）、[engine-architecture.md](engine-architecture.md) の仮定の表 1 |
| Inheritance で脇に置く札 | 両方。Estate トークンを乗せて、プレイヤーの場の近くに置く | Supply と、まだ買っていないこと | AD p.6、IN詳細 |
| Way を使うか | 両方。Way を使った札は向きを変えて示す | Way of the Mouse の札が何か（公開）、手札 | ME p.3、ME p.14 |
| Way of the Mouse の脇の札 | 両方。準備で表向きに脇に置く | なし（準備で決まる） | ME p.14、仮定の表 1（脇は原則として公開） |
| 酒場マット | 両方。マットの札は表向きと読む（AD p.5 は表か裏かを書かない。[engine-architecture.md](engine-architecture.md) の「見えるもの」の表の読みに従う。Q-0025）。呼ぶと場に出る | 自分のマットの札、解決した札が何で、まだ場にあるか | AD p.5、engine-architecture.md の「見えるもの」の表の読み |
| Royal Carriage を呼ぶか | 両方（呼んだ札が場に出る） | 上と同じ | AD p.5、RC詳細 |
| Debt トークン | 両方。数は公開と読む（勝利点トークンは誰でも数えてよいと EM p.3 が書き、Debt について書いた所はない） | 自分の Debt の数と、今のコイン | EM p.3、EM p.4 |
| Debt を返すか | 両方（コインと Debt の数が変わる） | 上と同じ | E24負債 |
| Estate トークン | 両方 | どのプレイヤーの、どの札の上か | AD p.6 |
| Possession のターン | 操る人が操られた人の決定を全部行い、操られた人の手札、酒場マット、Debt を見る。操られた人の酒場マットの Royal Carriage を呼ぶか、Way を使うかも操る人が決める。返せる Debt は操られた人が前から持つ分で、そのターンに操る人が受け取った分は返せない（どれも読み。[adventures.md](../rules/cards/adventures.md)、[menagerie.md](../rules/cards/menagerie.md)、[empires.md](../rules/cards/empires.md)） | 操られた人の手札と、上の各行 | PO詳細、POトークン、E24負債、[alchemy.md](../rules/cards/alchemy.md) の Possession の項目 4 と 5 |

## ユーザーへの問い

[open-questions.md](../rules/open-questions.md) に足した。各問いに、最小の例、2つの答え、モデルが当面置く仮定、その仮定のある場所を書いた。

- Q-0019 Way of the Mouse の札の使用に、もう一度 Way を使えるか。ME p.3 を字のとおりに取ると使える（B）。ユーザーの答え（2026-12-17）: 使えない（A）。モデルとエンジンは A で（`WayLegal`）、使用はいつも終わる。B なら、プレイヤーは脇の札の指示を変えずに、このターンの使用の数をいくらでも増やせる（`MouseReadsA`、`MouseReadsB`）。置いたまま使う他の札の使用に Way を使えることは出典で決まるので、この問いから外した。
- Q-0020 Supply の Throne Room が手札の Duration を2回使う時、2025 年の Duration の規則のもとで、Band of Misfits は残り、2回目の効果は残るか。モデルの仮定: 残る（`TRKeeps`）。ユーザーの答え（2026-12-17）: 残らず、そのターンに捨て札になる（B）。エンジンは単位 2 から B を作る。モデルは直していない。
- Q-0021 Debt をいつ返せるか（カードの指示の途中でも返せるか）。仮定: 手番のプレイヤーのフェイズの決定の時だけ（モデルの外。エンジンの決定の一覧）。
- Q-0022 Adventures のトークンが、Inheritance の脇の札の使用に働くか。仮定はモデルの外（トークンをモデルに入れていない）。

## 単位の切り方

統括の前の計画は、この群を1つの単位、次に Reserve の札と Trait と Landmark、次に Nocturne の札だった。統括は PR 25 のレビューの順を採った。理由は、モデルが示す結び付き（P7: 4つの場の札が1つの手順を使う）に、レビューが見つけた2つの結び付きを足したものである。1つ目に、エンジンの札で自分を動かすのは Reserve の札（Royal Carriage、Ratcatcher）だけなので、Reserve の札が動くまで、置いたまま使う札で P2 と P3 をテストできない。2つ目に、Overlord は Debt を返せないと対局に入れない（買うと 8 Debt を受け取り、購入の決定が `todo!()` の `PayDebt` を出す）。

| 単位 | 中身 | 宣言の消すものと形を変えるもの（上の「今の宣言では表せない規則」の番号） | 使い始める、消す expect の項目 | 足すエンジンのテスト | 前に答えが要る問い |
|---|---|---|---|---|---|
| 1 | `Step::Call` と Ratcatcher。酒場マットから呼ぶこと（`fire` の酒場の分） | 計画は `Step::Call` を動かすこと。単位 1（PR 27）は `Step::Call` を消し、呼ぶことを `turn::fire` と `call` に入れた。4 のうち `Step::ToTavern` が `me.this` を読む所も単位 1 が作った | `Step::Call` を使い始める計画だった。単位 1 は使い始めずに消した | 単位 1 が足したもの: `ratcatcher.rs` の組んだテスト（使用と呼ぶこと、1つの窓で2枚を呼ぶこと、空の手札、Caravan の引きとの順、Throne Room で1回だけマットへ動き呼んだ札は動かないこと（P2 の土台）、Possession のターン、Outpost のターン、ゲームの終わりの数え方を2つ、見え方を5つ）、`setup.rs` の `ratcatcher_s_call_reaches_the_start_term`、自己検査の `reserve` の数えとそのテスト、照合の始めの廃棄の項と組んだ3つの場合、`check_mutations.sh` の4行、Python の `test_reserve.py`。P1、P5、P6 の全部の探索（上の「全部の探索の範囲と鍵」）はまだなく、単位 1 は足していない | なし |
| 2 | Band of Misfits と、置いたまま使う1つの手順（`Step::PlaySupply`、使用の数、`Played` の窓、Way の決定の場所、`ActionResolved` の窓を開かないこと、自分を動かす動詞の失敗、`keeps` の登録）。単位 2 で作った。Q-0020 の答え B のとおり、Supply の Throne Room は `keeps` に何も足さず、2回目からの使用が後のターンに残すものを落とす（`Plan::play`） | 4 の残り（`Step::ToTavern` は単位 1 で `me.this` を読むようになった。Band of Misfits の `Me` に `This::Supply` を作り、ほかの自分を動かす動詞を同じ決まりで書く）、5（置いたまま使う札の使用の名指し方と窓）、6 のうち Band of Misfits の `allows`（Duration の除外）、`Me::host` の説明 | `This::Supply` を使い始める | P2 と P3（Band of Misfits で Supply の Ratcatcher を使う）、P4（上の T1、T3 と Caravan の行）、P5、P6、P8（T5）、P10（T4、T6）。T8 のうち Band of Misfits の分は単位 5 に移した | Q-0020（2026-12-17 にユーザーが B と答えた） |
| 3 | Royal Carriage と `Step::Replay`、窓の規則（呼べるのは `me.this` が場にある時だけ）。単位 3（PR 32）で作った。自己検査と自然な対局の照合は、呼び出しが使い直す札を自分の記録（`selfcheck::Resolving`）から決める | 5（`EngineFrame::Resolved` が `me.this` で窓を開く） | なし | P4（Royal Carriage で Caravan を使い直すと Royal Carriage も残る）、P6（置いたまま使った札の後に呼ぶ手が出ない）、P1（使い直しの繰り返しが積みを伸ばさない） | なし |
| 4 | Overlord と Debt の返済 | 1（`Step::Become`、`Plan::become_card`、`State::acting_as`、`Zones::act_as` を消し、`play_supply` に移す）、6 のうち Overlord の `allows`（Command と Duration の除外）、7（`PayDebt` を返せる決定に置く。turn-structure の手順 6） | `State::acting_as` と `Zones::act_as` を消す | P6（Overlord の合法な手）、P7（Band of Misfits と Overlord の双子）、T9 のうち作ったコストでの単体、Debt の返済の単体 | Q-0021（Debt をどの決定で返せるか） |
| 5 | Inheritance と Way of the Mouse | 2（`inherited_by`、`behavior_of` と `types_of` の Estate の扱い。turn-structure の W3、7.5、10.2）、3（`This::Aside` と `Step::PlayAside` が脇の記録を名指す）、6 のうち Inheritance の `allows` | `This::Aside`（形を変える）、`Impl::way`、`Impl::buy`、`Place::Buyable` を使い始める | P7（Estate と Way of the Mouse の双子）、P9（T7）、P2（脇の記録が残る）、P4（T2）、T8（Band of Misfits の分と Estate の分）、Q-0019 の答えに合わせた P1 | Q-0019（Way of the Mouse の札の使用の Way）、Q-0022（Adventures のトークン） |

この後の Reserve の札と Trait と Landmark、Nocturne の札は、前の計画のとおりでよい。

## 確かめていないこと

- 範囲の外の全部（上の「範囲」）。とくに、2人以上の相互作用、Possession のターン、コストを下げる効果、`Commands` の手札での2枚以上の山と2枚以上の Royal Carriage、Duration の後のターン。
- 上の「モデルが確かめない規則」の T4、T8、T9。どの性質も落とさない。
- コストの比べの Debt と Potion の部分。モデルの Overlord は Command なので、Command の判定で先に外れ、Debt の部分が Band of Misfits や Overlord の選べる札を決めることはない。獲得の札（`Arm`）の「4 コイン以下」では、Debt の部分が Overlord を外し、Potion の部分が `Pot` を外すが、出す手と合法な手が同じ `Le` を読むので、比べを誤らせても性質は落ちない（T9 の数）。この単位は、Debt の比べを確かめたとは言わない。
- Way of the Mouse の脇の札が別の札を使う時の残り方（脇の札が Throne Room で、手札の Duration を使う形）。P4 の歴史の決め方は、Way を使った使用の札を、置いたまま使った場の札と同じに扱う（読み。直接書いた出典はない）。P4 を確かめる実行の脇の札は `Exp` だけなので、この形には届かない（双子の `TwinMouse` は届くが、P4 を確かめない）。
- Adventures のトークンと、「前に使った札」を読む札（港の村のような参照）は、モデルに入れていない。モデルは使用の順（`plays` と `log`）を持つので、カードの単位がその種の札を受け入れる時に足せる。
- エンジンのコードそのもの。この単位は `engine/` を変えず、上の表の宣言を読んだだけである。
- Q-0020 の答え B。モデルの `TRKeeps` は A（Band of Misfits が Throne Room の代わりに残る）を書いたままで、ユーザーの答えの後に直しておらず、走らせ直していない。P4 の合格は A のモデルについてのものである。エンジンは単位 2 から B を作り、B は単位 2 のテストだけが確かめる。
- Vassal と Reckless を含む、エンジンの札の種類の上での入れ子の終わり（上の P1 の段落の推論で、モデルの実行ではない）。
- 出典の読みのうち「読み」と書いたもの（直接書いた出典がない）。
