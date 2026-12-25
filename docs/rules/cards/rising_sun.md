# Rising Sun のカード（王国 25 種、Event 10 種、Prophecy 15 種）

Rising Sun の札と Event と Prophecy の裁定を、札ごとに短く書く。実装はこの文書に従う。

出典は `sources/rulebooks/text/` の Rising Sun のルールブック（2024 年。以下 RisingSun-2024）と同じ PDF で、ページは PDF のページである。札の効果の数（コイン、Debt、獲得の上限）は、PDF のページの札の画像を拡大して読んだ。ルールブックの後の変更は、日本語のドミニオン wiki の次のページを読んで確かめた。どのページもリポジトリには入れない。

- 旭日発表に伴う 2024 年版エラッタ（2025-03-04 の版。以下 E24負債）: Debt の返し方
- 2025 年 2 月のエラッタ（以下 E25）: Band of Misfits と Overlord と Inheritance と Way of the Mouse の対象、場を離れた Duration
- 2026 年 4 月のエラッタ（2026-05-06 の版）: この拡張の札はない
- 2021 年の版替わり（Alchemy、Adventures、Empires、Nocturne、Renaissance）に伴う変更の解説（以下 E2021）: 移動した札の使用

ほかの本は Dominion-2021（基本の第2版、2021 年）と Intrigue-2022 を使う。どちらも `sources/rulebooks/text/` にあり、ページは PDF のページである。

E25 と 2026 年 4 月のエラッタに、この拡張の札を名指しする項はない。札ごとの wiki のページは手元にないので、各項の内容は 2024 年のルールブックと札の画像による。

札の文面は写さず、私たちの言葉で書いた。コストと種別は `data/cards/rising-sun/` と同じである。ルールブックで決まらない読みは「読み」と書き、[未決の質問](../open-questions.md) にしたものは ID を添える。

## 共通の決まり

### 準備

- Event は王国の 10 山に数えないランドスケープである（RisingSun-2024 p.2）。
- 王国に Omen の札が1種でもあれば、Prophecy を1枚だけ無作為に選ぶ。Omen が何種あっても1枚である（RisingSun-2024 p.2、p.3）。Young Witch の Bane のように王国に足した山の Omen も数える（読み）。Riverboat の脇の札が Omen の場合は Q-0220。
- 選んだ Prophecy に Sun トークンを置く。2人戦は 5 個である（RisingSun-2024 p.3）。
- Prophecy が Approaching Army なら、Attack の王国の山を1つ足す（その項）。
- Riverboat を使うなら、脇の札を1枚決める（その項）。
- 山は各 10 枚で、この拡張に勝利点の王国の札はない（RisingSun-2024 p.2）。Heirloom、Supply の外の山、初期デッキを変える札はない。

### Omen、Sun トークン、Prophecy

Omen は Kitsune、Mountain Shrine、Poet、River Shrine、Rustic Village、Tea House の6種である。

1. Prophecy の札と残りの Sun の数は、準備の時から両方のプレイヤーに見える。
2. Omen の札の「+1 Sun」は、その札の指示の一番最初にある（RisingSun-2024 p.4）。Prophecy から Sun を1個取る。個数は両プレイヤーで共有する。
3. 最後の1個を取った時点で Prophecy が働き始め、ゲームの終わりまで両方のプレイヤーに働く（RisingSun-2024 p.3）。解決中の Omen の残りの指示、同じ手の残りの効果も、働き始めた後の決まりに従う。
4. Sun が残っている間、Prophecy の文は何もしない。0 個になった後の「+1 Sun」は何もしない（RisingSun-2024 p.4）。
5. 「最後の Sun を取った時」と書く Prophecy（Divine Wind、Kind Emperor）の能力は、取った瞬間に、Omen の指示の途中で解決する（RisingSun-2024 p.9 の Kind Emperor）。
6. Sun を取るのは、Omen の指示をたどるたびである。Throne Room、Royal Carriage、Daimyo、Practice で2回使えば2個取る。Band of Misfits、Overlord、Riverboat、Inheritance の Estate で札を動かさずに使っても取る。Way を指示の代わりに使うと指示をたどらないので取らない（[menagerie.md](menagerie.md) の Way の一般の規則）。
7. 働き始めた Prophecy が「使った後」に働く場合（Approaching Army、Great Leader）、最後の Sun を取った Omen 自身の使用にも働く（読み、Q-0225）。
8. 「ターンの始め」「Clean-up の始め」の能力は、働き始めた後に最初に来るその時点から働く。

### Shadow

Shadow は Alley、Fishmonger、Ninja、Ronin、Tanuki の5種で、裏面がほかの札と違う（RisingSun-2024 p.4）。

シャッフル:

- シャッフルする時、Shadow の札は混ぜた束の一番下に置く。複数あれば下でどの順でもよく、ほかに下に置く指定の札（Plunder の Fated。[plunder.md](plunder.md)）と混ぜてもよい（RisingSun-2024 p.4）。エンジンは一番下に置く札どうしを無作為に並べる（読み、Q-0222）。
- 下に置くのはシャッフルの時だけである。獲得した時や、山札に札を置く時には下に送らない。その後の動きで一番下でなくなることもある（RisingSun-2024 p.4）。
- 山札に札が残ったままシャッフルする時は、混ぜた束を残りの下に置くので、束の Shadow は山札全体の一番下になる。前から山札にある Shadow は動かない。
- 山札の全部を混ぜ直す指示でも同じである。開始の山札に Shadow はない。

使い方:

- Action の札を手札から使える時には、山札のどこにある Shadow でも代わりに使える（RisingSun-2024 p.4）。Action フェイズでは、ふつうの使用と同じく Action を1つ使う。
- Throne Room のように手札の Action を使わせる指示でも、山札の Shadow を選べる（RisingSun-2024 p.4）。手札が空でも選べる。任意の指示なら選ばなくてよい。
- 使い方はほかの使用と同じで、山札から場に出し、指示に従う。引くことではないので、シャッフルは起きない。抜いた後の山札の順は変わらない。
- 山札の Shadow は手札にはない。手札の札を捨てる、廃棄する、公開する指示の対象にならない（RisingSun-2024 p.4）。
- 捨て札の Shadow は使えない。
- Way は Shadow の使用にも使える。

見えるもの:

- 裏面は5種それぞれに固有で、裏面だけで札の名前が分かる（RisingSun-2024 p.4 が5枚の裏面を固有のものとする。読み、Q-0221）。裏向きの所にある Shadow は、持ち主にも相手にも名前まで分かる。Shadow でない札の裏面はどれも同じである。
- 山札: どの位置にどの Shadow があるかを両方が知る。シャッフルで下に置いた Shadow の順も同じである。持ち主は山札の裏面をいつでも見て調べられる（p.4）。
- 手札: どの Shadow を何枚持つかを相手も知る。Shadow を引くと、どれを引いたかが両方に分かる。
- 裏向きの脇やマット（Biding Time、[seaside.md](seaside.md) の Haven と Native Village など）: 中の Shadow とその名前を相手も知る。ほかの拡張の文書が裏向きの札を持ち主だけが知るとする所でも、Shadow は例外である。
- 手札の何枚かを一度に捨てると、相手が見る札は一番上の1枚だが（Q-0009）、手札に残る裏面との差で、どの Shadow が手札を離れたかは分かる。
- Possession のターンは、操る人が操られた人の山札の Shadow を使うかを決める（[alchemy.md](alchemy.md) の Possession。読み）。

### Debt

Debt の決まりは [empires.md](empires.md) の「Debt」にある。RisingSun-2024 p.3 も同じ内容で、返せる時は 2024 年の変更が正しい（E24負債。自分のターンならいつでも）。この拡張で加わる点は次のとおりである。

- コストに Debt がある札は Artist（8 Debt）、Daimyo（6 Debt）、Mountain Shrine（5 Debt）、Event の Continue（8 Debt）である。
- 指示で Debt を受け取るのは Change、Craftsman、Gold Mine、Imperial Envoy、Litter、Root Cellar、Event の Credit、Prophecy の Harsh Winter である。Change 以外は、すでに Debt を持っていても受け取り、指示の残りも行う（RisingSun-2024 p.5、p.6）。Change は Debt を持つと +3 コインだけになる。受け取った後は、返すまで札も Event も買えない。
- 「コスト N 以下」「コストちょうど N」は Debt のある札を含まない（RisingSun-2024 p.3）。
- コストの比べ方は、コインと Debt を別々に見る。コイン 4 と 6 Debt はどちらも他方より高くない。6 Debt はコイン 0 より高い（RisingSun-2024 p.3）。
- 「廃棄した札よりコイン 2 多いまで」のような上限は、Debt の部分を持ち越す。Artist を廃棄した Tanuki は Daimyo を獲得できる（RisingSun-2024 p.3）。
- コインの値下げ（Flourishing Trade、Bridge）は Debt に効かない（RisingSun-2024 p.3）。
- Possession のターンに受け取るはずの Debt は、操る人が受け取る（[empires.md](empires.md)）。指示で受け取る Debt も同じと読む。

### Command と、もう一度使う札（Daimyo）

- この拡張の Command は Daimyo だけである。コストが Debt で、Command でもあるので、Band of Misfits、Overlord、Inheritance は対象にできない。
- Daimyo と Practice の扱いは、それぞれの項にある。
- Band of Misfits、Overlord、Inheritance、Way of the Mouse は Duration を対象にしないので、Riverboat と Samurai は対象にならない（E25）。

### Event

Event の一般の決まりは [adventures.md](adventures.md) の「Event」にある。RisingSun-2024 p.4 も同じで、次の点を加える。

- 同じ Event は、Buy とコストが足りれば何回でも買える。この拡張で回数の制限がある Event は Continue（1ターンに1回）だけである。ほかの拡張の制限のある Event は、それぞれの文書にある（[adventures.md](adventures.md) の「Event」など）。
- Event のコストは、札の値下げを受けない。
- Event を買った後は、財宝を出せない。Continue で Action フェイズに戻った後の扱いは Continue の項にある。
- Event は Buy フェイズに効果を行うので、その中で引いた財宝は出せず、増えた Action は Action フェイズがもう来なければ使えない。

### Duration

Duration の場への残り方と、場を離れた時の扱いは [seaside.md](seaside.md) の「共通の決まり」にある。Daimyo に使われた Duration があると、Daimyo もその Duration が捨てられるまで場に残る（RisingSun-2024 p.4 から p.5）。

## 王国の札

### Alley（コスト 4、Action・Shadow、RisingSun-2024 p.5）

- +1 Card、+1 Action の後、手札を1枚捨てる。捨てるのは必須で、引いた札も捨てられる。手札がなければ何も捨てない。
- 山札から使える（Shadow）。山札の Alley 自身が場に出てから引くので、自分を引くことはない。
- 山札の Alley は、この捨てる指示の対象にならない（p.4）。

### Aristocrat（コスト 3、Action、RisingSun-2024 p.5）

- 解決する時点で場にある自分の Aristocrat の枚数で、1つだけ行う。
  - 1 か 5 枚: +3 Actions
  - 2 か 6 枚: +3 Cards
  - 3 か 7 枚: +3 コイン
  - 4 か 8 枚: +3 Buys
- 0 枚か 9 枚以上なら何もしない。
- 数えるのは場の札の枚数で、使った回数ではない。Throne Room や Daimyo で2回使うと、同じ枚数で2回行う。
- Band of Misfits や Overlord が Supply の Aristocrat を使う時、その札は場にないので数えない。場に Aristocrat がなければ何もしない。

### Artist（コスト 8 Debt、Action、RisingSun-2024 p.5）

- +1 Action の後、場にある自分の札のうち、同じ名前がちょうど1枚の名前の数だけ引く。引く数は引く前に一度だけ数える。
- Artist が場に1枚だけなら、自分も数える。2枚以上なら Artist は数えない。
- 前のターンから場に残る Duration（Samurai など）も数える（p.5）。脇の札や酒場マットの札は場にないので数えない。

### Change（コスト 4、Action、RisingSun-2024 p.5）

- 解決する時点で Debt を1つでも持っていれば、+3 コインだけを行う。
- Debt がなければ、手札を1枚廃棄し、廃棄した札よりコインの多いコストの札を1枚獲得し、コインの差の数の Debt を受け取る。
  - 廃棄は手札があれば必須。手札がなければ何も起きない。
  - 上限はない。Copper を廃棄して Province を獲得すると 8 Debt である（p.5）。
  - 比べるのはコインだけで、コインが同じか少ない札は獲得できない。Potion や Debt の有無は問わない（p.5）。コインが 0 の Debt の札（Artist、Daimyo、Mountain Shrine）は獲得できない。
  - 当てはまる札があれば獲得は必須。なければ廃棄だけで、Debt は受け取らない。
- 効果の途中でなくても Debt は返せるので、使う前に返すかどうかで、行う側を選べることがある（p.5）。

### Craftsman（コスト 3、Action、RisingSun-2024 p.5）

- 2 Debt を受け取り、コスト 5 以下の札を1枚獲得する。
- 獲得は、当てはまる札があれば必須。Debt や Potion のあるコストの札は獲得できない（p.3）。
- 前から Debt があっても獲得する（p.5）。獲得できる札がなくても Debt は受け取る（読み: 2つは別の指示である）。

### Daimyo（コスト 6 Debt、Action・Command、RisingSun-2024 p.5）

- +1 Card、+1 Action。このターンの次に自分が使う、Command でない Action を、解決の後でもう一度使う。
- もう一度使うのは必須である（p.5）。その札が自分を廃棄していても使う。場を離れた札は動かさず、指示に従う。
- Command の札（Daimyo、Band of Misfits、Overlord、Inheritance の Estate）は対象にならず、Daimyo は次の札を待つ。ターンが終わるまでに来なければ何もしない（p.5）。
- Throne Room は Command でないので対象になる。Throne Room の解決の後に Throne Room をもう一度使う。Throne Room が使った札は「次の札」ではない（読み）。
- Daimyo を2枚使ってから Craftsman を使うと、合わせて3回使う（p.5）。待っている分は全部、次の1枚に働く。
- もう一度の使用も使用である。Attack は使用ごとに Moat の窓が開き、Way は使用ごとに選べる。Action は減らない。
- 次の札が Duration なら、Daimyo もその札と一緒に場に残る（p.4 から p.5）。残らない場合の Daimyo は、そのターンの Clean-up で捨てる。
- 対象の札を Way で使っても、札は使ったので Daimyo は働く。Daimyo 自身を Way で使うと、待つ効果はできない。
- 次の Action が、Command の札が Supply や脇から使う札の場合は Q-0226（読み: その札が次の札になる）。
- Enlightenment の後は Treasure も Action なので、次に出す財宝が対象になる。

### Fishmonger（コスト 2、Action・Shadow、RisingSun-2024 p.5）

- +1 Buy、+1 コイン。
- 山札から使える（Shadow）。

### Gold Mine（コスト 5、Action、RisingSun-2024 p.5）

- +1 Card、+1 Action、+1 Buy。その後、Gold を1枚獲得して 4 Debt を受け取ってもよい。
- 2つは一組で、Gold だけを獲得することはできない（p.5）。前から Debt があってもよい（p.5）。
- Gold の山が空でも選べて、Gold は得られず 4 Debt だけを受け取る。できることは行うという一般の決まりによる（Dominion-2021 p.4。読み、Q-0228）。

### Imperial Envoy（コスト 5、Action、RisingSun-2024 p.5）

- +5 Cards、+1 Buy、2 Debt を受け取る。
- 前から Debt があっても全部行う（p.5）。引けた枚数が少なくても Debt は受け取る。

### Kitsune（コスト 5、Action・Attack・Omen、RisingSun-2024 p.6）

- +1 Sun の後、次の4つから違う2つを選ぶ。
  1. +2 Actions
  2. +2 コイン
  3. 相手は Curse を1枚獲得する
  4. Silver を1枚獲得する
- 2つは上の順に行う（p.6）。行えないもの（空の山）も選べる。
- 選ぶのは Sun を取った後である。取った Sun で Prophecy が働き始めれば、選ぶ前から働く（p.6）。
- Attack なので、選ぶ内容に関わらず、使うと Moat を見せられる。Moat は 3 の Curse を止め、ほかの選択は使った人に働く。Curse の山が空なら何も起きない。

### Litter（コスト 5、Action、RisingSun-2024 p.6）

- +2 Cards、+2 Actions、1 Debt を受け取る。全部必須で、前から Debt があっても行う（p.6）。

### Mountain Shrine（コスト 5 Debt、Action・Omen、RisingSun-2024 p.6）

- +1 Sun、+2 コイン。手札を1枚廃棄してもよい。その後、廃棄置き場に Action が1枚でもあれば +2 Cards。
- 廃棄置き場の Action は、誰がいつ廃棄したものでもよく、この使用で廃棄した札でもよい（p.6）。廃棄しなくても条件は調べる。
- 種別は条件を調べる時点の種別で見る。Enlightenment の後は財宝も当てはまる。

### Ninja（コスト 4、Action・Attack・Shadow、RisingSun-2024 p.6）

- +1 Card の後、相手は手札が 3 枚になるまで捨てる。3 枚以下なら何もしない。捨てる札は相手が選ぶ。
- 捨てる時に相手が見る札は一番上の1枚で、枚数も分かる（Q-0009）。どの Shadow が手札を離れたかは裏面から分かる（[Shadow](#shadow)）。
- 山札から使える（Shadow）。山札から使っても Attack なので Moat を見せられる。

### Poet（コスト 4、Action・Omen、RisingSun-2024 p.6）

- +1 Sun、+1 Card、+1 Action。山札の一番上を公開し、コスト 3 以下なら手札に入れる。
- Debt や Potion のあるコストの札は 3 以下でない（p.6）。手札に入れない札は、山札の一番上に戻る（p.6）。
- 手札に入れるのは必須である。山札が空なら捨て札をシャッフルし、それもなければ何も公開しない。
- コストは公開した時点の値下げ後のコストを見る。

### Rice（コスト 7、Treasure、RisingSun-2024 p.6）

- +1 Buy。場にある自分の札の種別の数だけコインを得る。
- 1枚の札の種別は全部数え、同じ種別は何枚あっても1回である。Daimyo、Litter、Fishmonger、Copper 3 枚、Rice なら、Action、Command、Shadow、Treasure の4つで 4 コインである（p.6）。
- コインは使った時に一度だけ数える。後から場に出た札は増やさない。
- 自分が場にある間は Treasure が必ず数に入る。「全部の財宝を出す」でまとめて出すと額が変わりうるので、出す順は結果に関わる（実装の注意）。

### Rice Broker（コスト 5、Action、RisingSun-2024 p.6）

- +1 Action の後、手札を1枚廃棄する。廃棄は手札があれば必須。
- 廃棄した札が Treasure なら +2 Cards、Action なら +5 Cards。両方の種別を持てば 2 枚引いてから 5 枚引く（p.6）。どちらでもなければ引かない（p.6）。
- 種別は廃棄した時点のものを見る。Inheritance を買った人のターンの Estate は Action である。Enlightenment の後は Copper も Action と Treasure の両方で、合わせて 7 枚引く（p.8）。
- 廃棄の時の能力は、引く前に解決する。

### River Shrine（コスト 4、Action・Omen、RisingSun-2024 p.6）

- +1 Sun。手札を 2 枚まで廃棄してもよい（0 枚でもよい）。
- このターンの Clean-up の始めに、このターンの Buy フェイズに自分が札を1枚も獲得していなければ、コスト 4 以下の札を1枚獲得する。
- 廃棄しなくても獲得する（p.6）。獲得は、当てはまる札があれば必須。
- Action フェイズの獲得は関係しない。Buy フェイズが複数あれば、どれか1つで獲得していれば起きない（p.6）。買っていない獲得（Event の効果）も Buy フェイズの獲得である。
- 使った回数だけ別々に働く。Clean-up の始めの獲得は Buy フェイズの獲得でないので、複数の分が全部獲得できる（p.6）。
- 獲得した札は捨て札に行くので、次の手札を引く時にシャッフルがあれば混ざる。
- Possession のターンは、操られた人は何も獲得しないので条件を満たし、獲得は操る人のものになる（読み、[turn-structure.md](../turn-structure.md) の手順 8.1）。

### Riverboat（コスト 3、Action・Duration、RisingSun-2024 p.6）

準備:

- この対局で使わない、コスト 5 ちょうどの Duration でない Action の札を1種選び、1枚を脇に置く（p.6）。Debt や Potion のあるコストは 5 ちょうどでない。脇の札は両方のプレイヤーに見える。
- その札が準備を要求するなら、その準備も行う（p.6）。

使い方:

- 使った時には何も起きない。次の自分のターンの始めに、脇の札を動かさずに使う（p.6）。
- 脇の札の使用は使用である。Action は減らず、Attack なら Moat の窓が開き、Omen なら Sun を取る。Way は選べる（[menagerie.md](menagerie.md) の「脇の札の使用に Way を使えるか」）。
- 脇の札は脇から動かない。自分を廃棄する、山に戻す、マットに置くといった指示はその部分が何もせず、それを条件にする続きも起きない（p.6）。
- ターンの始めの他の効果との順は持ち主が選ぶ。
- Riverboat はふつう、次の自分のターンの Clean-up で捨てる。使った脇の札がもっと長く残る効果を持てば、同じだけ残る（p.6。Crown で Duration を使う例）。
- Throne Room で使うと、次のターンの始めに脇の札を2回使う。
- 脇の札は場にも Supply にもない。場の札を数える効果に入らず、獲得できない。

### Ronin（コスト 5、Action・Shadow、RisingSun-2024 p.6）

- 手札が 7 枚になるまで1枚ずつ引く。山札と捨て札が尽きたら止まる。7 枚以上持っていれば引かない（p.6）。
- 山札から使える（Shadow）。山札の Ronin は場に出てから引くので、手札の枚数に入らない。

### Root Cellar（コスト 3、Action、RisingSun-2024 p.6）

- +3 Cards、+1 Action、3 Debt を受け取る。前から Debt があっても全部行う（p.6）。

### Rustic Village（コスト 4、Action・Omen、RisingSun-2024 p.7）

- +1 Sun、+1 Card、+2 Actions。その後、手札を 2 枚捨てて +1 Card してもよい。引いた札も捨てられる（p.7）。
- 引くのは 2 枚捨てた時だけである。手札が 1 枚の時も捨てることを選べて、その1枚を捨てるが、引かない（Intrigue-2022 p.5 の Mill が同じ形の指示をこう扱う。読み）。手札がなければ何も起きない。
- 2 枚を捨てると、相手に見えるのは枚数と一番上の1枚である（Q-0009）。

### Samurai（コスト 6、Action・Duration・Attack、RisingSun-2024 p.7）

- 使った時に一度だけ、相手は手札が 3 枚になるまで捨てる。捨てる札は相手が選び、見えるのは枚数と一番上の1枚である（Q-0009）。
- 以後、自分のターンの始めごとに +1 コイン。ゲームの終わりまで場に残り、捨てない（p.7）。捨てさせるのは最初の一度だけである（p.7）。
- Throne Room で2回使うと、捨てさせるのは実質1回目だけで、ターンごとの +1 コインが2つになる。その Throne Room も場に残り続ける。
- Moat は相手の捨てを止める。自分の +1 コインは止まらない。
- Samurai が何かの指示で場を離れると、そのターンの終わりに後の効果を失う（[seaside.md](seaside.md) の共通の決まり）。
- ターンの始めの +1 コインは、追加ターンと、持ち主が操られるターンでも得る（どちらも持ち主のターンである）。
- 場に残るので、Artist、Rice、Sea Trade、Receive Tribute、Amass が数える。

### Snake Witch（コスト 2、Action・Attack、RisingSun-2024 p.7）

- +1 Card、+1 Action。その後、手札の名前が全部違えば、手札を公開して Snake Witch を山に戻してもよい。戻せたら、相手は Curse を1枚獲得する。
- 手札は引いた後のものを見る。手札がなければ重複がないので条件を満たす（p.7）。
- 公開は任意である（p.7）。公開した手札は両方に見える。
- エンジンは、戻せる時だけ公開を聞く（仮定、[Q-0520](../open-questions.md)）。
- 戻せなければ、相手は Curse を獲得しない（p.7）。場にない時（Throne Room の2回目で1回目に戻した後、Supply や脇の札を動かさずに使った時）は戻せない。
- 1回目に戻さなければ、Throne Room の2回目で戻せる。
- Attack なので、戻すかに関わらず、使うと Moat を見せられる。Curse の山が空なら、戻すことはできるが何も獲得しない。
- 戻すと山は1枚増える。空だった山は空でなくなる。

### Tanuki（コスト 5、Action・Shadow、RisingSun-2024 p.7）

- 手札を1枚廃棄し、廃棄した札よりコイン 2 多いまでの札を1枚獲得する。
- 廃棄は手札があれば必須、獲得は当てはまる札があれば必須。手札がなければ何も起きない。
- 上限は廃棄した札の Debt を含む（[Debt](#debt)）。
- 山札から使える（Shadow）。山札の Tanuki 自身は手札にないので廃棄できない。

### Tea House（コスト 5、Action・Omen、RisingSun-2024 p.7）

- +1 Sun、+1 Card、+1 Action、+2 コイン。

## Event

### Amass（コスト 2、Event、RisingSun-2024 p.9）

- 自分の場に Action の札が1枚もなければ、コスト 5 以下の Action を1枚獲得する。
- 条件は買った時の場を見る。前のターンから残る Duration があると獲得できない。このターンに使って場を離れた札は数えない（p.9）。
- 獲得は、当てはまる札があれば必須。条件を満たさなくても Event は買える。

### Asceticism（コスト 2、Event、RisingSun-2024 p.9）

- 好きな数のコインを追加で払い、払った数と同じ枚数の手札を廃棄する。2 コインで買って 3 コインを追加すれば、合計 5 コインで 3 枚を廃棄する（p.9）。
- 払う数は、0 から、残りのコインと手札の枚数の小さい方までとする（読み。手札より多く払っても廃棄は増えない）。先に数を決めて払い、その後で廃棄する札を選ぶ。
- 廃棄は同時で、廃棄した札は全員に見える。

### Continue（コスト 8 Debt、Event、RisingSun-2024 p.9）

- 1ターンに1回だけ買える。買うと次を順に行う。
  1. Attack でないコスト 4 以下の Action を1枚獲得する。
  2. Action フェイズに戻り、獲得した札を使う。Action は減らない。
  3. +1 Action、+1 Buy。
- 8 Debt を受け取るので、返すまで次の札や Event は買えない。
- 獲得できる札がなくても、Action フェイズに戻り、+1 Action と +1 Buy を得る（読み）。
- 獲得した札が、獲得した時の能力（Progress の山札の上、Rapid Expansion の脇など）で獲得した先から移ると、使えない。最初の使用は札が期待する場所にある時だけ行う（E2021。Q-0227）。
- 戻っても、ターンの始めの能力は繰り返さない。次の Buy フェイズの始めの能力は、もう一度働く（p.9）。
- Event を買ったので、戻った後の Buy フェイズでも財宝は出せない（p.4。読み、Q-0121）。
- 使う札が Shadow でも、獲得した先から使う。
- Possession のターンは、操られた人は何も獲得しないので使う札がない。

### Credit（コスト 2、Event、RisingSun-2024 p.10）

- コスト 8 以下の Action か Treasure を1枚獲得し、そのコストの数の Debt を受け取る。
- Debt や Potion のあるコストの札は獲得できない（p.10）。
- コストは値下げ後の今の値である。獲得は当てはまる札があれば必須で、獲得できなければ Debt は受け取らない（読み）。

### Foresight（コスト 2、Event、RisingSun-2024 p.10）

- 山札の上から Action が出るまで公開し、その Action を脇に置き、残りは捨てる。
- 脇の札は、ターンの終わりに、次の手札を引いた後で手札に加える（p.10）。
- 山札が尽きたら捨て札をシャッフルして続ける。Action がなければ、公開した札を全部捨てる。
- 公開した札と脇の札は全員に見える。
- 2回買うと2枚を脇に置き、両方を手札に加える。

### Gather（コスト 7、Event、RisingSun-2024 p.10）

- コスト 3 ちょうど、4 ちょうど、5 ちょうどの札を、この順に1枚ずつ獲得する。
- どれも任意でない。当てはまる札がない額は飛ばし、残りは獲得する（p.10）。
- Debt や Potion のあるコストの札は、ちょうどの額に入らない。

### Kintsugi（コスト 3、Event、RisingSun-2024 p.10）

- 手札を1枚廃棄する。このゲームで自分が Gold を獲得したことがあれば、廃棄した札よりコイン 2 多いまでの札を1枚獲得する。
- Gold を今持っているかは関係ない（p.10）。プレイヤーごとに、ゲームを通した記録が要る。この記録は公開の事実である。
- 廃棄は手札があれば必須。手札がなければ獲得もない。Gold の獲得がなければ、廃棄だけである。
- Possession のターンに獲得するのは操る人なので、記録は操る人に付く。

### Practice（コスト 3、Event、RisingSun-2024 p.10）

- 手札の Action を1枚、2回使ってもよい。
- 解決の順は Throne Room と同じ（1回目を解決してから2回目）。Shadow は山札から選べる（p.4）。
- Buy フェイズに使う。引いた財宝は出せず、増えた Action は、Action フェイズに戻るか Flourishing Trade で Buy に使う時だけ意味がある。
- Duration を使うと2回分の効果が残る（p.10）。Event は札でないので場に残らず、場を離れた使い直しの札の決まり（[seaside.md](seaside.md)）の対象にもならない（読み）。

### Receive Tribute（コスト 5、Event、RisingSun-2024 p.10）

- このターンに自分が 3 枚以上獲得していれば、名前の違う Action を 3 枚まで獲得する。自分の場にある名前は獲得できない（p.10）。
- 条件は買った時に一度だけ調べる。フェイズを問わず獲得を数える。
- 1枚ずつ好きな順に獲得する。0 枚でもよい（p.10）。
- コストの上限はない。Debt や Potion のある札も獲得でき、買いではないので Debt は受け取らない。

### Sea Trade（コスト 4、Event、RisingSun-2024 p.10）

- 場の Action の枚数を数え、その枚数だけ引き、同じ枚数まで手札を廃棄してもよい。
- 引くのは必須、廃棄は任意である（p.10）。場に Action がなければ何も起きない。
- 引ける札が少なくても、廃棄できる数は場の Action の枚数である。
- 前のターンから残る Duration も数える。

## Prophecy

Prophecy は買うことも獲得することもできない。コストはない。働き始める前は何もせず、働き始めた後は両方のプレイヤーに働く。1つの対局に1枚だけなので、Prophecy どうしは重ならない。

### Approaching Army（Prophecy、RisingSun-2024 p.7）

- 準備で、Attack の王国の山を1つ、ふつうの 10 山に加えて Supply に置く。10 山に Attack があっても足す（p.7）。分割された山は、その山のランダマイザーが Attack なら Attack の山とする（p.7）。
- 足した山はふつうの王国の山で、獲得でき、空の山の数にも入る。この準備は Prophecy が働かなくても対局に影響する（p.7）。
- 働いた後は、Attack の札を使うたびに +1 コイン。使用の指示がすべて終わった後で得る（p.7）。
- Duration の Attack は、使ったターンだけである（p.7）。
- Way を使うなど、札の指示に従わなくても得る（p.7）。

### Biding Time（Prophecy、RisingSun-2024 p.7）

- 自分の Clean-up の始めに、手札を全部、裏向きで脇に置く。次の自分のターンの始めに手札に加える（p.7）。
- 全部が必須である。そのターンの Clean-up では手札を捨てず、次の手札の 5 枚はふつうに引く。
- 脇の札の中身は持ち主（と操る人）だけが見る。相手には枚数と、中の Shadow の名前が裏面から分かる（[Shadow](#shadow)。読み、Q-0221）。
- 脇の札は持ち主の札で、ゲームが終われば得点に数える。

### Bureaucracy（Prophecy、RisingSun-2024 p.7）

- コストがコイン 0 ちょうどでない札を獲得した時、Copper を1枚獲得する。必須である。
- Supply の外の札の獲得も含む（p.7）。Debt のコストを持つ札は 0 ちょうどでない（p.7）。Potion のある札も同じと読む。
- コストは獲得した時点の値下げ後の値で見る。Copper の山が空なら何もない。

### Divine Wind（Prophecy、RisingSun-2024 p.8）

最後の Sun を取った時に、一度だけ次を行う。

1. 王国の Supply の山を全部取り除く。10 山のほか、Young Witch の Bane のように足した山も取り除く（p.8）。
2. 新しい王国の山を無作為に 10 組出す。それぞれの準備（Potion の山など）も行う（p.8）。選び方は Q-0224。

- 取り除かないもの: Ruins、Potion、Platinum と Colony、基本の札の山（p.8）。
- Heirloom は配らない。Shelter と Platinum・Colony の使用は決め直さない。Liaison が出て Ally がなければ Ally を配る（p.8）。
- 取り除いた山はなくなる。空でも空の山に数えず、札を戻せない（p.8）。
- 山を取り除いても、Search（[plunder.md](plunder.md)）は働かない（p.8）。
- その山から得た札は、引き続き使える。山の上のトークンは外れる。Trait と Obelisk は取り除いた山の札に働き続け、Bane は Bane のままで、「この札を使う対局では」の能力も働き続ける（p.8）。
- 脇の札（Way of the Mouse、Riverboat）と廃棄置き場の札はそのままである（読み: Supply の王国の山でない）。
- 解決中の Omen は、残りの指示を続ける。

### Enlightenment（Prophecy、RisingSun-2024 p.8）

- 働いた後、Treasure はすべて Action でもある。種別を問う効果は両方を見る（p.8）。場所は問わない。
- Action フェイズに Treasure を使うと、指示に従わず、+1 Card、+1 Action だけを行う。Action を1つ使う。コインは得ない（p.8）。
- Buy フェイズに出す財宝はふつうに働く（p.8）。
- Action なので、Throne Room の対象になり、Way を使える（p.8）。Way を使えば Way の指示になる。
- Highwayman（Allies）は、Action フェイズに使う最初の Treasure の +1 Card、+1 Action を止められない（p.8）。
- Action フェイズの判定は使う時点のフェイズで見る。

### Flourishing Trade（Prophecy、RisingSun-2024 p.8）

- すべての札のコインのコストが 1 少なくなる。Supply、手札、山札のどこにある札でも同じで、ほかの値下げと重なる（p.8）。0 未満にならない。
- Debt と Event のコストは変わらない（p.3、p.4）。Potion の部分も変わらない（読み）。
- Buy フェイズに残っている Action の回数を、Buy の代わりに使える（p.8）。数えるのは Action の回数で、Action の札の枚数ではない。Action を1枚も使わなければ、1回の Buy が増える（p.8）。
- エンジンは Buy がなくなってから Action の回数を使う。Action の回数のほうが後で使い道が多いので、選ばせる必要がない（読み）。

### Good Harvest（Prophecy、RisingSun-2024 p.8）

- 各ターンに、名前の違う Treasure を最初に使うたびに、その財宝より先に +1 Buy、+1 コイン。
- Copper 4 枚と Silver 1 枚なら、合わせて +2 Buys、+2 コインである（p.8）。
- 得るのは、そのターンにその名前の財宝を最初に使う時だけである（p.8 の札の画像）。働き始める前に使った分は後から得ず（p.8）、同じ名前をもう一度使っても得ない（Q-0223）。

### Great Leader（Prophecy、RisingSun-2024 p.8）

- Action の札を使うたびに、その後で +1 Action（p.8）。使用のたびで、Throne Room の2回は2回である（読み）。
- 明示の例外（Snowy Village）がなければ、手札の Action は全部使える（p.8）。

### Growth（Prophecy、RisingSun-2024 p.9）

- Treasure を獲得した時、それより安い札を1枚獲得する。必須で、当てはまる札があれば獲得する（p.9）。
- 安いはコストの比べ方（[Debt](#debt)）による。
- 連鎖する。獲得した札が Treasure なら、また働く（p.9）。
- Copper のようにそれより安い札がない時は何もない。

### Harsh Winter（Prophecy、RisingSun-2024 p.9）

- 自分のターンに札を獲得した時、その札の山に Debt トークンがあれば全部受け取り、なければ山に Debt を 2 個置く。
- Supply の山でも Supply の外の山でも働く。廃棄置き場から獲得した札は、その札が属する山を見る。最初の Copper と Estate もそれぞれの山に属する（p.9）。山のない札は関係しない（読み）。
- 自分のターンでない獲得では、置きも受け取りもしない（p.9）。
- 山の上の Debt は両方に見える。受け取った Debt は返すまで買えない。
- Possession のターンは、獲得するのが操る人でターンは操られた人のものなので、何も起きない（読み）。

### Kind Emperor（Prophecy、RisingSun-2024 p.9）

- 自分のターンの始めと、最後の Sun を取った時に、Action を1枚、手札に獲得する。
- コストの上限はなく、任意でない（p.9）。Debt のある札も獲得でき、Debt は受け取らない。
- 最後の Sun を取った時は、取った人だけが獲得する（p.9）。Omen の指示の途中で行う。
- ターンの始めの窓の中で最後の Sun を取った時（Riverboat の脇の札が Omen の場合）は、取った時の1枚だけで、そのターンの始めの分はもうない（読み、Q-0229）。
- ターンの始めの他の効果との順は持ち主が選ぶ。

### Panic（Prophecy、RisingSun-2024 p.9）

- Treasure を使うたびに +2 Buys。場から捨てる時、その Treasure を元の山に戻す（p.9）。
- Supply の外の山にも戻す。山のない札（Heirloom）は戻さず、捨てる。Loot は山の一番上に戻す（p.9）。
- 戻すのは場から捨てる時だけである。働き始める前に出た財宝も、働いた後に捨てれば戻す（読み）。場で廃棄した財宝は捨てない。

### Progress（Prophecy、RisingSun-2024 p.9）

- 札を獲得するたびに、山札の上に置く。任意でなく、自分のターンでない獲得も含む（p.9）。
- 手札や脇に獲得する札も山札の上に置く（p.9 は獲得した札を全部置くとする）。
- 同じ獲得に働くほかの能力との順は獲得した人が選び、札が先に別の場所へ移っていれば動かさない。

### Rapid Expansion（Prophecy、RisingSun-2024 p.9）

- Action か Treasure を獲得した時、脇に置き、次の自分のターンの始めに使う。任意でない（p.9）。
- 脇の札は両方に見える。相手のターンに獲得した札も、次の自分のターンの始めに使う。
- 複数の札の順と、ほかのターンの始めの効果との順は持ち主が選ぶ（p.9）。
- 使用は Action の回数を使わない。財宝を使えばコインはそのターンに残る。
- 使う前に対局が終われば、脇の札は持ち主の札である。

### Sickness（Prophecy、RisingSun-2024 p.9）

- 自分のターンの始めごとに、次の1つを選ぶ。Curse を1枚獲得して山札の上に置くか、手札を 3 枚捨てる。
- どちらも、行えなくても選べる。手札が 3 枚未満なら、あるだけ捨てる（p.9）。何枚かを捨てると、相手に見えるのは枚数と一番上の1枚である（Q-0009）。
- 選ぶのは必須である。ほかのターンの始めの効果との順は持ち主が選ぶ。

## エンジンの既存の札との関係

- Throne Room、Royal Carriage、Practice、Daimyo が Omen を2回使うと、Sun を2個取る。
- Moat は Kitsune の Curse、Ninja、Samurai の捨て、Snake Witch の Curse を止める。
- Band of Misfits は自分より安い、Overlord はコスト 5 以下の、Command でも Duration でもない Action を対象にする。Debt のある札はコインの上限と比べられないので対象にならない（[dark_ages.md](dark_ages.md)、[empires.md](empires.md)）。使う札は Supply に残るので、場の札を数える Aristocrat はその札を数えず、Snake Witch は山に戻せない。
- Inheritance はコスト 4 以下の Alley、Aristocrat、Craftsman、Fishmonger、Ninja、Poet、River Shrine、Root Cellar、Rustic Village、Change、Snake Witch を脇に置ける。Estate は脇の札の種別を得ないので（[adventures.md](adventures.md)）、脇の札が Shadow でも Estate は山札から使えない。
- Way of the Mouse の脇の札はコスト 2 か 3 で、この拡張では Aristocrat、Craftsman、Fishmonger、Root Cellar、Snake Witch が候補である。
- Possession のターンに操られた人の Prophecy の能力が札を獲得させると、獲得は操る人のものになる（[turn-structure.md](../turn-structure.md) の手順 8.1）。
- Outpost のターンも、ターンの始めの能力（Kind Emperor、Sickness、Samurai）が働く。
