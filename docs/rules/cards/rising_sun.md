# Rising Sun のカード（王国 25 種、Event 10 種、Prophecy 15 種）

Rising Sun の札と Event と Prophecy の裁定を、札ごとに短く書く。エンジンはこの拡張の札をまだ1つも動かさないので、この文書が実装の拠り所になる。

出典は `sources/rulebooks/text/` の Rising Sun のルールブック（2024 年。以下 RisingSun-2024）と同じ PDF で、ページは PDF のページである。札の効果の数（コイン、Debt、獲得の上限）は、PDF のページの札の画像を拡大して読んだ。ルールブックの後の変更は、日本語のドミニオン wiki の次のページを読んで確かめた。どのページもリポジトリには入れない。

- 旭日発表に伴う 2024 年版エラッタ（2025-03-04 の版。以下 E24負債）: Debt の返し方
- 2025 年 2 月のエラッタ（以下 E25）: Band of Misfits と Overlord と Inheritance と Way of the Mouse の対象、場を離れた Duration
- 2026 年 4 月のエラッタ（2026-05-06 の版）: この拡張の札はない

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

- 持ち主は山札の裏面を見て、Shadow がどこにあるかをいつでも調べられる（RisingSun-2024 p.4）。持ち主は、どの位置にどの Shadow があるかを知るものとする（読み、Q-0221）。
- 相手も、山札と手札にある Shadow の裏面が見えるので、山札のどの位置と手札の何枚が Shadow かを知るものとする（読み、Q-0221）。
- Possession のターンは、操る人が操られた人の山札の Shadow を使うかを決める（[alchemy.md](alchemy.md) の Possession。読み）。

### Debt

Debt の決まりは [empires.md](empires.md) の「Debt」にある。RisingSun-2024 p.3 も同じ内容で、返せる時は 2024 年の変更が正しい（E24負債。自分のターンならいつでも）。この拡張で加わる点は次のとおりである。

- コストに Debt がある札は Artist（8 Debt）、Daimyo（6 Debt）、Mountain Shrine（5 Debt）、Event の Continue（8 Debt）である。
- 指示で Debt を受け取るのは Change、Craftsman、Gold Mine、Imperial Envoy、Litter、Root Cellar、Event の Credit、Prophecy の Harsh Winter である。すでに Debt を持っていても受け取り、指示の残りは行う（RisingSun-2024 p.5、p.6）。受け取った後は、返すまで札も Event も買えない。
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

- 同じ Event は、Buy とコストが足りれば何回でも買える。回数の制限がある Event は Continue（1ターンに1回）だけである。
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
- Gold の山が空の時は Q-0228（読み: 選べない）。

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
- 捨てた枚数と一番上の1枚だけが見える（Q-0009）。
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
