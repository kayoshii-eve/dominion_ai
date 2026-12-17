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
| 選ぶ時 | 使うたびに選ぶ。Throne Room や Royal Carriage で使い直す時も選び直す | BM詳細、OL詳細、RC詳細 |
| 互いを使わない決まり | Command の種別は、この種の札が互いを使うのを止めるためにある。Inheritance の Estate も、Inheritance を買った人のターンは Command | DA p.5、E19表、E22命令、IN表 |
| 置いたまま使う | 使った札は場に出ない。自分を動かす指示は失敗し、それを条件にする部分も起きない。Supply から獲得する指示などは働く | BM置く、BM場外、BM移動、ME p.14 |
| 使用の数 | 場の札の使用と、置いたまま使う札の使用は、どちらも Action の使用。場の札が先 | BM例1、IN屋敷 |
| 場に残る | 使った札が場に出ていたら離れたはずの Clean-up まで、場の札（Band of Misfits、Overlord、Estate）が残る | BM離れ、OL詳細、IN屋敷、DA p.5 |
| Royal Carriage | 場に残っている Action の解決の直後だけ。置いたまま使った札には呼べず、それを使った場の札には呼べる。Duration を使い直すと、それが場を離れるまで残る | RC詳細、AD p.14–15 |
| Inheritance の Estate | 買った人のターンだけ、全部の Estate が Command の Action。コストは 2、名前は Estate。脇の札の種別も能力も得ない | IN屋敷、IN詳細 |
| Debt | あると買えない。自分のターンならいつでも 1 コインで1つ返せる。Possession のターンでは操る人が受け取る | EM p.4、E24負債、POトークン |

出典で決まらないことは、[open-questions.md](../rules/open-questions.md) の Q-0019 から Q-0022 にした（下の「ユーザーへの問い」）。Q-0007 と Q-0008 は、この単位が読んだページで答えが出る（[empires.md](../rules/cards/empires.md) の末尾）。

## Throne Room とこの群

- Throne Room は手札の Action を1枚選び、2回続けて使う。1回目を解決し終えてから2回目に進み、Action を使わない（D2 p.14）。
- Throne Room で Band of Misfits か Overlord を使うと、使うたびに Supply から選び直す（BM詳細、OL詳細）。1回目の使用で山が空になれば、2回目はその山を選べない（[dark_ages.md](../rules/cards/dark_ages.md) の読み）。
- Band of Misfits と Overlord は Supply の Throne Room を選べる（Command でも Duration でもなく、コストが 4 コイン）。その Throne Room は手札の札を2回使い、手札の Command や Duration も使える（BM詳細）。
- Inheritance を買った人のターンに、Throne Room で手札の Estate を使うと、Estate を2回使い、毎回脇の札を使う（IN屋敷 と D2 p.14 からの読み）。
- Throne Room が Duration を2回使うと、Throne Room もその Duration と同じだけ場に残る（S2 p.3）。残るのは Duration を直接使った札だけである（E19持続）。Supply の Throne Room は場にないので、それを使った Band of Misfits が代わりに残る（DA p.5、BM離れ）。2025 年の Duration の規則（E25持続）との関係は Q-0020。
- 何回か使う札の使用ごとに、Way を使うかを選ぶ（ME p.3）。使用ごとに Royal Carriage を呼べる（RC詳細）。

## モデル

### 道具と、それが答えること

問いは「この群の札をどう重ねても、使う手順は終わり、規則が言う札だけが動き、規則が言う札だけが場に残るか」である。まだコードがないので、エンジンの形に合わせた設計のモデルを TLA+ で書き、TLC で全部の順を調べた。使う手順は入れ子の呼び出しなので、PlusCal の再帰の手続き `Play` で書き、TLA+ に翻訳したものを同じファイルに置いた（`PlayInPlace.tla`）。道具は `.orchestrate/tools/README.md` の TLC（tla2tools v1.8.0 の jar。起動すると `TLC2 Version 2026.12.16.022133 (rev: 7c00e6c)` と表示する）と、その JDK 21 である。

1つの `Play(k, this, of, host, become)` は、1回の使用である。`k` は指示に従う札の種類、`this` は指示の「この札」が指す札、`of` はその使用の札がある所（性質 P3 のための写し）、`host` は使用の後の効果のために場に残る札（エンジンの `Me::host`）、`become` は旧い規則の変種だけが使う。手順は [turn-structure.md](../rules/turn-structure.md) の手順 7 に合わせた。

1. 使用の数を1つ増やす（`PCount`）。
2. Way を使うかを選ぶ（`PWay`）。Way of the Mouse を選ぶと、Mouse の札を `this = Aside("mouse")` で使う。
3. 種類の指示に従う（`PCmd`、`PEst`、`PTR`、`PArm`、`PSimple`）。
4. 解決し終えた直後に、Royal Carriage を呼ぶかを選ぶ（`PRCWin`）。呼ぶと、同じ場の札をもう一度使う。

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

- Way は、置いたまま使う札も含めて、Action の全部の使用に出す。ただし、Way of the Mouse が Mouse の札を使う、その使用には出さない（`WayLegal`、Q-0019）。
- Supply の Throne Room が手札の札を使う時、その札を場に残すのは Throne Room の場に残る札、つまりそれを使った Band of Misfits、Overlord、Estate である（`TRKeeps`、Q-0020）。
- Royal Carriage の使い直しは Throne Room の規則による使用なので、Band of Misfits と Overlord は使い直すたびに選び直す（RC詳細と BM詳細 からの読み）。
- 双子の組では、Way of the Mouse が使う札は Supply にもあり、2 か 3 コインに限らない（Band of Misfits と同じ札を比べるため）。ME p.14 の「王国にない」と「2 か 3 コイン」を `TwinMouse` だけ外した。比べるのは手順で、準備の条件ではない。

## 性質

各性質を1文で、壊れた時の害とともに書く。TLC の結果は「数」の節にある。

| # | 性質（`PlayInPlace.tla` の名前） | 壊れた時の害 |
|---|---|---|
| P1 | どの使用も終わる。使用の入れ子は `MaxDepth` を超えない（`PlaysEnd`） | 1つの使用が止まらず、エンジンのフレームの積み（`STACK_CAP` 96）が溢れて止まるか、対局が終わらない |
| P2 | 場にない札は、自分の指示では動かない（`NotMovedWhenNotInPlay`） | Supply の札や脇の札が消え、山の数、Inheritance、Way of the Mouse が壊れる |
| P3 | 各使用で、指示の「この札」は、その使用の札を指す（`ThisIsThePlayedCard`） | 置いたまま使った札の「自分を廃棄」が、Band of Misfits や Estate を廃棄する（2019 年の前の規則） |
| P4 | フェイズの後に場に残る札は、出典が言う札である（`StaysAsTheSourcesSay`） | 札が早く捨て札に戻るか、山札の巡りから長く外れる |
| P5 | Supply の山は、そこから獲得した分だけ減る（`PileChangesOnlyByGains`） | 山が早く尽き、ゲームの終わりの判定と選べる札が変わる |
| P6 | どの決定も、合法な手だけを、合法な手を全部出す（`OfferedIsLegal`） | 規則にない手を選べるか、規則が許す手を選べない |
| P7 | 置いたまま使う札が同じなら、同じ決定で同じ結果になる。使った場の札が Band of Misfits でも Overlord でも Estate でも Way of the Mouse でも変わらない（`SameResultAnyHost`） | 同じ規則を4つの道で別々に実装し、1つだけ違う結果を出す |

P1 を保証する決まりは次の2つである。Band of Misfits、Overlord、Inheritance は Command を選べず、Inheritance を買った人のターンの Estate は Command である（DA p.5、E19表、E22命令、IN表）。そのため、置いたまま使う札は Command でなく、Supply や脇から別の札を使うことはない。手札から札を使う札（Throne Room）は手札を減らし、Royal Carriage の呼び出しは酒場の札を減らす。残る道は Way で、Way of the Mouse が Mouse の札を使う使用に Way を出さないこと（Q-0019 の仮定）が止める。下の変種 `LoopCommand` と `LoopMouse` は、それぞれを外すと入れ子が止まらないことを示す。

P6 について。本体のモデルでは、手順が出す手（`CmdOffered`、`RCOffered`、`WayOffered`）は、変種でない時は出典から書いた式（`CmdLegal`、`RCLegal`、`WayLegal`）そのものである。Throne Room、獲得、Action フェイズの決定は、出す手と合法な手が同じ式である。そのため本体の合格は、到達できるどの決定でもこれらの式が使われることを示すだけで、式が出典と合うことは示さない。式が出典と合うことは、カードのページの出典で確かめる。この性質の役目は2つある。カードの単位がエンジンの合法手をこれらの式と比べる時の基準になることと、今のエンジンの宣言が式と違う所を変種 `EngineFilters`、`EngineInherit`、`RcOnHost` で示すことである。

P7 の確かめ方。双子の組では、2つの対局を続けて動かす。1つ目（Band of Misfits）は自由に決め、置いたまま使う札の使用の中の決定を記録する。2つ目（別の場の札）は記録と同じ決定をする。場の札の使用が解決し終えた時の状態を、場の札を `HOST`、置いたまま使う札の場所（Supply か脇か）を `notinplay` と名前を替えて比べる。同じ決定ができなければ（記録にない手、記録の残り）違いに数える。出典が言う違いで、比べる前に名前を替えたもの: 場の札の種類（Band of Misfits、Overlord、Estate、Village）と、置いたまま使う札のある所。出典が言う違いで、この比べの外にあるもの: Band of Misfits と Overlord の選べるコストの範囲、Way of the Mouse の札が 2 か 3 コインで王国にないこと、Adventures のトークンが Estate の脇の札に働くか（Q-0022）、Way of the Mouse の札の使用に Way を出さないこと（Q-0019。双子の組は、置いたまま使う札の最初の使用で Way を使わないものだけを比べる）。

本体の合格が示すこと。性質ごとに、モデルの中で規則が1か所に書いてあるか、いくつかの道を通るかが違うので、合格の重さも違う。

- P1 は、手順の組み合わせ（Throne Room、Royal Carriage、Way、3つの置いたまま使う道）を全部たどった結果で、入れ子の深さの上限を測った（下の「数」）。
- P2、P3、P5 の規則は、手順の1か所（`CanMove`、`ThisFor`、`PCmd` の山の扱い）にある。合格は、ほかのどの道（Throne Room の中、Royal Carriage の使い直し、Way）もそこを迂回しないことを示す。
- P4 の `keeps` の登録と、出典の言い方の `direct` は、変種でない時は同じ所で書く。合格は、Royal Carriage と Supply の Throne Room を重ねても2つが合うことを示す。
- P6 は上のとおり。
- P7 は、3つの道（`PCmd`、`PEst`、`PWayGo` の `call Play`）が同じ手続きに入ることを、結果の比べで確かめる。道ごとに `this` と `of` が違う（Supply か脇か）ので、手続きがそれを読んで結果を変えれば落ちる。

## 数

コマンドは [models/play-in-place/README.md](models/play-in-place/README.md) のとおりで、どれも1回の実行の出力である。TLC は 4 つのワーカー（`-workers 4`）で動かした。この機械は 16 コアで、他のエージェントと共有しているので、時間は参考の値である。負荷は各実行の終わりに `uptime` が表示した1分の平均である。

| 実行 | TLC の結論（表示した行） | 生成した状態 | 異なる状態 | 深さ | 反例の状態の数 | 時間（TLC の表示） | 終了コード | 負荷（終了時の1分平均） |
|---|---|---:|---:|---:|---:|---|---:|---:|
| `Commands` | `Model checking completed. No error has been found.` | 17,884,571 | 16,920,307 | 125 |  | 01min 49s | 0 | 9.82 |
| `Inherit` | `Model checking completed. No error has been found.` | 284,587 | 267,652 | 95 |  | 02s | 0 | 9.82 |
| `Mouse` | `Model checking completed. No error has been found.` | 553,851 | 522,956 | 110 |  | 05s | 0 | 9.52 |
| `InheritWide` | `Model checking completed. No error has been found.` | 5,375,562 | 5,044,374 | 112 |  | 33s | 0 | 9.84 |
| `MouseWide` | `Model checking completed. No error has been found.` | 11,404,988 | 10,759,405 | 132 |  | 01min 10s | 0 | 11.67 |
| `TwinEstate` | `Model checking completed. No error has been found.` | 527 | 513 | 90 |  | 00s | 0 | 11.67 |
| `TwinOverlord` | `Model checking completed. No error has been found.` | 541 | 527 | 91 |  | 00s | 0 | 11.69 |
| `TwinMouse` | `Model checking completed. No error has been found.` | 1,814 | 1,783 | 131 |  | 00s | 0 | 11.69 |
| `LoopCommand` | `Error: Invariant PlaysEnd is violated.` | 82 | 78 | 44 | 31 | 00s | 12 | 11.69 |
| `LoopMouse` | `Error: Invariant PlaysEnd is violated.` | 132 | 124 | 44 | 22 | 00s | 12 | 11.69 |
| `MovesInPlace` | `Error: Invariant NotMovedWhenNotInPlay is violated.` | 34 | 31 | 22 | 13 | 00s | 12 | 11.69 |
| `ThisIsHost` | `Error: Invariant ThisIsThePlayedCard is violated.` | 18 | 16 | 13 | 13 | 00s | 12 | 11.69 |
| `HostNotKept` | `Error: Invariant StaysAsTheSourcesSay is violated.` | 72 | 68 | 42 | 42 | 00s | 12 | 11.69 |
| `ChargePile` | `Error: Invariant PileChangesOnlyByGains is violated.` | 13 | 11 | 8 | 8 | 00s | 12 | 11.69 |
| `EngineFilters` | `Error: Invariant OfferedIsLegal is violated.` | 13 | 11 | 8 | 8 | 00s | 12 | 11.16 |
| `EngineInherit` | `Error: Invariant OfferedIsLegal is violated by the initial state:` | 表示なし | 表示なし | 表示なし | 1 | 00s | 12 | 11.16 |
| `RcOnHost` | `Error: Invariant OfferedIsLegal is violated.` | 20 | 18 | 15 | 15 | 00s | 12 | 11.16 |
| `OldEstate` | `Error: Invariant SameResultAnyHost is violated.` | 28 | 28 | 28 | 28 | 00s | 12 | 11.16 |
| `OverlordBecomes` | `Error: Invariant SameResultAnyHost is violated.` | 29 | 29 | 29 | 29 | 00s | 12 | 11.16 |

- 本体と双子の組と広げた組の 8 つは `No error has been found` を表示し、変種の 11 は狙った性質の `is violated` を表示した。どの実行も 5 分より短い。最も長いのは `Commands` である。
- 双子でない実行の「深さ」は TLC の状態の列の深さで、使用の入れ子の深さではない。入れ子の深さは、`MaxDepth` だけを替えた設定（`sed 's/MaxDepth = 8/MaxDepth = N/' Commands.cfg` などで作った一時のファイル）で測った: `Commands` は 6（`MaxDepth = 5` で `PlaysEnd` が落ち、6 で通った。6 の実行は `Finished in 02min 40s`）、`Inherit` と `Mouse` は 5（4 で落ち、5 で通った）。どれも上限の 8 より浅い。
- 構文: `tla2sany.SANY MC.tla` は `SANY2 Version 2.2 created 08 July 2020` を表示し、エラーも警告も出さなかった（`grep -c -i warning` が 0）。

## 誤った変種

各変種は、1つの決まりをわざと誤らせた `.cfg` で、狙った性質だけを確かめる。どれも TLC が反例を出した（下の数は「数」の節の実行のもの）。各項目は、設定、外した決まり、落ちた性質と反例の状態の数、反例を使用の列に言い直したもの、の順である。

1. `LoopCommand.cfg`。Band of Misfits と Inheritance の Command の制限を外した（`noCommandRestriction`。この変種だけ、Estate トークンの下に Band of Misfits を置ける）。`PlaysEnd` が落ちた（31 状態）。手番のプレイヤーは Inheritance を買っている。手札の Estate を使う。Estate は脇の Band of Misfits を置いたまま使う。Band of Misfits は Supply の Estate の山（このターンは Command の Action で 2 コイン）を選び、置いたまま使う。その Estate がまた脇の Band of Misfits を使う。使用の列は Estate、Band of Misfits、Estate、Band of Misfits、Estate、Band of Misfits で、入れ子が `MaxDepth` の 6 を超えた。どこにも止まる理由がない。
2. `LoopMouse.cfg`。Way of the Mouse の札の使用にも Way を出す（`wayOnMouseCard`。Q-0019 の答え B）。`PlaysEnd` が落ちた（22 状態）。手札の Village を使い、Way of the Mouse を選ぶ。脇の `Exp` を使う。その使用でまた Way of the Mouse を選び、脇の `Exp` をまた使う。使用の列は Village、`Exp`、`Exp`、`Exp`、`Exp`、`Exp` で、入れ子が 6 を超えた。プレイヤーが選び続ける限り止まらない。
3. `MovesInPlace.cfg`。置いたまま使う札も自分の指示で動ける（`inPlaceMoves`）。`NotMovedWhenNotInPlay` が落ちた（13 状態）。手札の Band of Misfits を使い、Supply の `Exp` を選ぶ。`Exp` の「自分を廃棄」が、Supply の `Exp` を廃棄置き場に動かし、+2 コインを与えた。`Exp` の山は 1 枚から 0 枚になり、廃棄置き場に `Exp` がある。
4. `ThisIsHost.cfg`。置いたまま使う札の「この札」が場の札を指す（`thisIsHost`。2019 年の前の Overlord の規則と同じ形）。`ThisIsThePlayedCard` が落ちた（13 状態）。Band of Misfits で Supply の `Exp` を使う。`Exp` の「自分を廃棄」が Band of Misfits を廃棄し、+2 コインを与えた。Supply の `Exp` は残る。
5. `HostNotKept.cfg`。Supply の Throne Room が、使った札の `keeps` に自分の場の札を入れない（`hostNotKept`）。`StaysAsTheSourcesSay` が落ちた（42 状態）。手札の Band of Misfits を使い、Supply の Throne Room を選ぶ。Throne Room は手札の Duration を2回使う。フェイズを終えると、Duration は場に残り、出典の言い方では Duration を（Supply の Throne Room を通して）直接使った Band of Misfits も残る。手順の記録では Duration だけが残り、Band of Misfits は捨て札に戻る。
6. `ChargePile.cfg`。置いたまま使うと、札を山から取る（`chargePile`）。`PileChangesOnlyByGains` が落ちた（8 状態）。手札の Band of Misfits を使い、Supply の Village を選んだ所で、獲得はないのに Village の山が 1 枚から 0 枚になった。
7. `EngineFilters.cfg`。Band of Misfits と Overlord の合法手の式を、`origin/main` の `engine/src/cards/` の宣言どおりにした（`engineFilters`）。`OfferedIsLegal` が落ちた（8 状態）。手札の Overlord を使う。宣言の式（Action で 5 コイン以下）は Band of Misfits、Village、Throne Room の山を出し、出典の式は Village と Throne Room だけを出す（Band of Misfits は Command）。
8. `EngineInherit.cfg`。同じ変種で、Inheritance の式を見る。`OfferedIsLegal` が最初の状態で落ちた。Supply が Duration と Village の時、宣言の式（勝利点でない Action で 4 コイン以下）は Duration を含み、出典の式（Command でも Duration でもない）は含まない。
9. `RcOnHost.cfg`。置いたまま使う札の使用の解決の後に、場の札を的に Royal Carriage を出す（`rcOnHost`。今の `EngineFrame::Resolved` の形）。`OfferedIsLegal` が落ちた（15 状態）。手札の Band of Misfits を使い、Supply の Village を置いたまま使う。Village の使用の解決の直後に、Royal Carriage を呼ぶ手が出た。出典では、Village は場にないので呼べず、合法な手は「呼ばない」だけである。
10. `OldEstate.cfg`。Estate が脇の札の指示を自分としてたどる（`estateOldRule`。AD p.17 と、今の `Step::Play` の `inherited_by` の形）。`SameResultAnyHost` が落ちた（28 状態）。1つ目の対局は、Band of Misfits で Supply の `Exp` を使う。使用は Band of Misfits と `Exp` の2回で、`Exp` の廃棄は失敗し、コインは 0、廃棄置き場は空。2つ目の対局は、Estate が `Exp` の指示を自分としてたどる。使用は Estate の1回で、Estate が廃棄され、+2 コイン。比べた状態が違う。
11. `OverlordBecomes.cfg`。Overlord が選んだ札に「なる」（`overlordBecomes`。EM p.10 と、今の `Step::Become` の形）。`SameResultAnyHost` が落ちた（29 状態）。10 と同じ形で、2つ目の対局では Overlord が廃棄され、使用は Overlord の1回、+2 コイン。

## 通った時に言えること

上の境界の中で、7つの性質は全部の到達できる状態で成り立った（P4 は双子でない実行で、P7 は双子の実行で確かめる）。言えるのは、この境界の中のこのモデルについてだけである。モデルはエンジンの写しではなく、エンジンの形に合わせた設計である。性質がエンジンで成り立つかは、カードの単位が下の「コードがすべきこと」のテストで確かめる。境界の外（上の「範囲」）で起きることは、このモデルからは何も言えない。

## コードがすべきこと

読んだエンジンの宣言は `origin/main` の `2c6bfee` のものである。カードの単位がこの表を使う時、宣言がそれより後に変わっていれば、表の行を読み直す。

### モデルの動作からエンジンの手順へ

| モデル | エンジン（`origin/main` の宣言） | カードの単位がすること |
|---|---|---|
| `Act`、`ActGo`（手札から使う） | `ActionPhase`、`Step::Play { from: Loc::Hand }` | そのまま |
| `PCount` | `plan_play` の `Turn::played.bump` | 置いたまま使う札の使用でも、その札の種類で数える |
| `PWay`、`PWayGo` | `EngineFrame::ChooseWay`、`ChooseWay::resume`（`todo!()`）、`Impl::way`、Mouse の `play_aside` | `resume` を書き、`WayLegal` の決まり（Q-0019）で Way を出す |
| `PCmd`、`PCmdGo` | Band of Misfits と Overlord の `Choose::allows`、`Plan::play_supply`、`Step::PlaySupply`（`todo!()`） | 両方とも Command と Duration を除く（下の表）。Overlord も `play_supply` を使う |
| `PEst` | 今は `Step::Play` が `State::inherited_by` で Estate の代わりに脇の札の指示をたどる | Estate の使用（Command）が、脇の札を `Step::PlayAside` で置いたまま使う |
| `PTR`、`PTRIn`、`PTRCall` | `ThroneRoom::Choose::resume`、`Plan::play(.., Some(me), 2)`、`Step::Play { by }` | そのまま。置いたまま使う Throne Room の `me.host` は、それを使った場の札である |
| `PArm` | `Plan::gain`、`Step::Gain` | そのまま |
| `PSimple` の自分を動かす指示 | `Step::ToTavern(me)` は `me.host` を動かす | `me.this` を動かし、`This::InPlay` でなければ何もしない（`moved: 0`） |
| `PRC`、`PRCWin`、`PRCGo`、`PRCCall` | `EngineFrame::Resolved` が `me.host` の札で `ActionResolved` の窓を開く。Royal Carriage の `call`、`Step::Call`、`Plan::replay`、`Step::Replay`（`todo!()`） | 窓は `me.this` が場の札で、その札がまだ場にある時だけ開く |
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
| `direct` | モデルの写し（出典の言い方）。エンジンは `keeps` から導く |
| `offer` | 止まった決定の合法手（`State::legal`） |
| `Inheritor` | 手番のプレイヤーの `Tokens::inherited` |
| `stack` | フレームの積み |

### 性質からエンジンのテストへ

| # | カードの単位が足すテストか全部の探索 |
|---|---|
| P1 | 単体: Inheritance を買った人のターンに、Band of Misfits と Overlord の合法手に Estate の山が出ない。Way of the Mouse の札の使用に Way の決定が出ない（Q-0019 の答えに合わせる）。全部の探索: 下の範囲で、どの `step` も決定か終わりを返し、フレームの積みが準備の `stack_bound` を超えない |
| P2 | 単体: Overlord で Supply の Royal Carriage を使う。Royal Carriage は Supply に残り、Overlord は場に残り、酒場マットは変わらない。Estate と Way of the Mouse の脇の札でも同じ（脇の記録が残る） |
| P3 | 同じテストで、場の札（Overlord、Estate、Way に使った札）が動かないことを見る |
| P4 | 単体: Band of Misfits で Supply の Throne Room を使い、手札の Caravan を2回使う。Clean-up で Caravan と Band of Misfits が残る（Q-0020 の答えに合わせる）。Royal Carriage で Caravan を使い直すと、Royal Carriage も残る |
| P5 | 全部の探索で、各状態の Supply の山の数が、最初の数から獲得した数を引いたものに等しい |
| P6 | 全部の探索で、各決定の合法手（`State::legal`）を、この文書の式（`CmdLegal`、`TRLegal`、`RCLegal`、`WayLegal`、Inheritance の `InhLegal`）と比べる |
| P7 | 単体の組: 同じ札を、Band of Misfits、Overlord、Estate、Way of the Mouse で、同じ答えの列で使い、区画と数を、場の札の名前を替えて比べる（`selfcheck::kit::Game`） |

全部の探索の範囲と鍵。最初の検証（[formal-verification.md](formal-verification.md)）と同じく、本物の `State` を節点にし、1つの遷移を1つの答えにする。範囲は、2人戦、王国に Band of Misfits、Overlord、Throne Room、Royal Carriage、Village、Caravan、Workshop、Ratcatcher、Way of the Mouse（脇の札は Village か Ratcatcher）、Inheritance を買った状態（脇の札は Village、Workshop、Throne Room のどれか）、手札 3 枚と Action 2、各山 1 枚。鍵は、各区画の種類ごとの数、場の記録（種類、`keeps`、場にあるか）、長く脇に置く記録、`Turn` の Action とコインと使用の数、スタックのフレームの種類の列である。最初の検証で学んだとおり、手で置く部分（手札、山の数）を鍵の外に置くなら、通った時に言えることはその部分を読まないコードについてだけになる。その部分を書く。

### 今の宣言では表せない規則（カードの単位が消すか形を変える）

この単位の主な結果である。どれも `origin/main` の宣言を読んだもので、動かしていない。

1. `Step::Become`、`Plan::become_card`、`State::acting_as`、`Zones::act_as`: Overlord が選んだ札に「なる」規則は 2019 年に消えた（E19表、OL表）。今の Overlord は `play_supply` を使う。消してよい。変種 `OverlordBecomes` は、この形で Overlord が自分を廃棄し、使用の数が1つ少なくなることを示す。
2. `Step::Play` の `inherited_by`、`State::behavior_of(Estate, Whose::Player(owner))`、`types_of(Estate, Whose::Player(owner))`: AD p.17 の旧い規則（持ち主の Estate が脇の札の種別と能力を得る）を実装している。今は、Inheritance を買った人のターンに、誰の Estate でもどこにあっても Command の Action で、使うと Estate の使用と脇の札の使用の2回になり、脇の札の「この札」は脇の札である（IN屋敷、IN表）。種別は手番のプレイヤーで決まり、Estate の持ち主では決まらない。[turn-structure.md](../rules/turn-structure.md) の W3（Estate が受け継いだ札のトリガーを持つ）と 10.2（Duration かどうかを受け継いだ札で判断する）も旧い規則で、直す必要がある。変種 `OldEstate` は、この形で Estate が自分を廃棄し、使用の数が1つ少なくなることを示す。
3. `This::Aside` は、どの脇の札かを持たない。Way of the Mouse の札と、各プレイヤーの Inheritance の札があるので、長く脇に置く記録を名指す形（たとえば `This::Aside(記録)`）が要る。`Step::PlayAside { me }` も同じ。
4. `Step::ToTavern(me)` は `me.host` を動かす。Overlord が Supply の Royal Carriage を使うと、Overlord が酒場マットへ動く。`me.this` を動かし、場の札でなければ失敗させる。後の単位が足す自分を動かす動詞（自分の廃棄、山へ戻す、山札へ置く、脇に置く）も同じ決まりにする。変種 `ThisIsHost` が害を示す。
5. `EngineFrame::Resolved` と `About::Play(me.host)`: 置いたまま使う札の使用が解決した時、`me.host` は場の札（Band of Misfits）なので、`ActionResolved` の窓が開き、Royal Carriage が場の札を早すぎる時に使い直せてしまう。変種 `RcOnHost` が示す。同じく `Played` の窓と `Fired::play`（`PlayId`）は場の記録でしか使用を名指せないので、置いたまま使う札の使用を「その札の種類の、場にない使用」として名指す形が要る（Merchant のような「使った時」の効果が、Band of Misfits でなく使った札を見るため）。
6. 合法手の式: Band of Misfits の `allows` に Duration の除外がない。Overlord の `allows` に Command と Duration の除外がない。Inheritance の `allows` は「勝利点でない」で、今の「Command でも Duration でもない」（勝利点の Action は選べる）と違う（E25表、IN詳細）。変種 `EngineFilters` と `EngineInherit` が示す。
7. `BuyAnswer::PayDebt`: Debt を返すのが購入の答えだけにある。2024 年の規則では自分のターンならいつでも返せる（E24負債）。どの決定に返す手を足すかは Q-0021。
表せるが、説明が足りないもの: `Me::host` の説明（`card.rs`）は、Band of Misfits が後の効果を持つのは旧い文面の時だけと書く。それは正しいが、今の規則でも、Supply の Throne Room が手札の Duration を使う時は、Band of Misfits が Duration の `keeps` に入って場に残る（BM離れ、DA p.5。Q-0020 の仮定）。保留効果の `hosts` にはならない。説明にこの場合を足す。

### 使われ始める `#[expect(dead_code)]` の項目

PR 24 が印を付けた 26 項目（`.orchestrate/dominion-engine/reports/review-pr24.md` の THE EXPECTS と、PR 24 の head `1aaedd7` の `git grep -n 'expect(' engine/src`）のうち、この群の単位が使い始めるもの:

- `card.rs` の `This::Supply` と `This::Aside`（上の 3 のとおり、`Aside` は形を変える）。
- `card.rs` の `Impl::way`（Way の選択）。
- `card.rs` の `Impl::buy` と `decision.rs` の `Place::Buyable`（Inheritance を Event として買う）。
- `turn.rs` の `Step::Call`（Royal Carriage を呼ぶ）。

消す候補: `state.rs` の `State::acting_as` と `zones.rs` の `Zones::act_as`（上の 1）。残りの 18 項目（`Live::InPlay`、`receive_hex`、`CardFrame`、`Impl::id`、`Impl::has_play`、`Impl::receive`、`Impl::keep_until_cleanup`、`Impl::companions`、`Among::from`、`Steps::planned`、`Hex::id`、`StateCard::card_bits`、`ids.rs` の `mod table`、`Observation::public`、`State::whose`、`PileOrder::Runs`、`PileOrder::Shuffled`、`Zones::deck_empty`）は、この群では使わない。

## 誰が何を知るか

| 決定、区画、印 | 誰が見るか | 決めるプレイヤーの観測に要るもの | 出典 |
|---|---|---|---|
| Band of Misfits、Overlord が選ぶ山 | 両方。選んだ札の使用は表向きで、Supply は公開 | Supply の各山の一番上の札と枚数、コスト、このターンの Estate の種別（手番のプレイヤーが Inheritance を買ったか）、自分の手札（選んだ札が Throne Room なら） | AD p.7（使うことは表向きに出して従うこと）、[engine-architecture.md](engine-architecture.md) の仮定の表 1 |
| Inheritance で脇に置く札 | 両方。Estate トークンを乗せて、プレイヤーの場の近くに置く | Supply と、まだ買っていないこと | AD p.6、IN詳細 |
| Way を使うか | 両方。Way を使った札は向きを変えて示す | Way of the Mouse の札が何か（公開）、手札 | ME p.3、ME p.14 |
| Way of the Mouse の脇の札 | 両方。準備で表向きに脇に置く | なし（準備で決まる） | ME p.14、仮定の表 1（脇は原則として公開） |
| 酒場マット | 両方。マットの札は表向き。呼ぶと場に出る | 自分のマットの札、解決した札が何で、まだ場にあるか | AD p.5、[engine-architecture.md](engine-architecture.md) の 597 行目の読み |
| Royal Carriage を呼ぶか | 両方（呼んだ札が場に出る） | 上と同じ | AD p.5、RC詳細 |
| Debt トークン | 両方。数は公開と読む（勝利点トークンは誰でも数えてよいと EM p.3 が書き、Debt について書いた所はない） | 自分の Debt の数と、今のコイン | EM p.3、EM p.4 |
| Debt を返すか | 両方（コインと Debt の数が変わる） | 上と同じ | E24負債 |
| Estate トークン | 両方 | どのプレイヤーの、どの札の上か | AD p.6 |
| Possession のターン | 操る人が操られた人の決定を全部行い、操られた人の手札、酒場マット、Debt を見る | 操られた人の手札と、上の各行 | PO詳細、[alchemy.md](../rules/cards/alchemy.md) の Possession の項目 4 と 5 |

## ユーザーへの問い

[open-questions.md](../rules/open-questions.md) に足した。各問いに、最小の例、2つの答え、モデルが当面置く仮定、その仮定のある場所を書いた。

- Q-0019 Way of the Mouse の札の使用に、もう一度 Way を使えるか（使えるなら使用が止まらない）。仮定: 使えない（`WayLegal`）。
- Q-0020 Supply の Throne Room が手札の Duration を2回使う時、2025 年の Duration の規則のもとで、Band of Misfits は残り、2回目の効果は残るか。仮定: 残る（`TRKeeps`）。
- Q-0021 Debt をいつ返せるか（カードの指示の途中でも返せるか）。仮定: 手番のプレイヤーのフェイズの決定の時だけ（モデルの外。エンジンの決定の一覧）。
- Q-0022 Adventures のトークンが、Inheritance の脇の札の使用に働くか。仮定はモデルの外（トークンをモデルに入れていない）。

## 単位の切り方

統括の前の計画は、この群を1つの単位、次に Reserve の札と Trait と Landmark、次に Nocturne の札だった。モデルが示した結び付きから、この群を次の3つに分けることを勧める。

1. 置いたまま使う1つの手順。`Step::PlaySupply` と `Step::PlayAside` を、`this` が場の札でない1回の使用として書く（使用の数、`Played` の窓、Way の決定、`ActionResolved` の窓を開かないこと、自分を動かす動詞の失敗、`keeps` の登録）。カードは Band of Misfits と Overlord（Overlord は `play_supply` に移し、`Become` と `act_as` を消す）。性質 P1、P2、P3、P5、P6 の単体のテストと、Band of Misfits と Overlord の双子のテストを足す。理由: 4つの道が同じ手順を使うことが P7 の中身で、最初に1つの手順を作れば、残りの道はそれを呼ぶだけになる。
2. Inheritance と Way of the Mouse。Event の購入（`BuyAnswer::Event`、`Impl::buy`、`Place::Buyable`）、長く脇に置く記録を名指す `This::Aside`、手番のプレイヤーで決まる Estate の種別、`inherited_by` と W3、10.2 の旧い規則の削除、Way の選択（Q-0019 の答え）。理由: どちらも長く脇に置く記録を名指す同じ形を要り、Estate の種別の直しは `types_of` の全部の呼び手に効くので、1つの単位で見直す。
3. Royal Carriage と Debt。`Step::Call`、`Step::Replay`、`ActionResolved` の窓を `me.this` で開くこと、Duration を使い直した時に残ること、Debt の返済（Q-0021 の答え）。理由: Royal Carriage は 1 の窓の決まりの上に立ち、Debt は Overlord の購入から来るが使う手順とは結び付かない。Reserve の札（Ratcatcher）は Royal Carriage と同じ `Step::Call` を使うので、この単位に入れてよい。

順は 1、2、3。Reserve の札と Trait と Landmark、Nocturne の札は、この後で前の計画のとおりでよい。Q-0019 と Q-0020 の答えは 2 と 1 の前にあると、仮定のまま書いて直す手間がない。

## 確かめていないこと

- 範囲の外の全部（上の「範囲」）。とくに、2人以上の相互作用、Possession のターン、コストを下げる効果、2枚以上の山、2枚以上の Royal Carriage、Duration の後のターン。
- Debt はモデルに入れていない。Overlord の 8 Debt のコストが「5 コイン以下」と「この札より小さい」に入らないことだけを、合法手の式で確かめた。
- Adventures のトークンと、「前に使った札」を読む札（港の村のような参照）は、モデルに入れていない。モデルは使用の順（`plays`）を持つので、カードの単位がその種の札を受け入れる時に足せる。
- エンジンのコードそのもの。この単位は `engine/` を変えず、上の表の宣言を読んだだけである。
- 出典の読みのうち「読み」と書いたもの（直接書いた出典がない）。
