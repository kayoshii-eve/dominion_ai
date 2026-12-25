# Empires のカード（2人戦）

Empires の札のうち、2人戦の対局に入るもの全部を、私たちの言葉で短く書く。王国の札（分割された山と Castle を含む）、Event、Landmark である。カードの文面は写さない。

## 出典

- 「EM p.N」は手元の Empires のルールブック（`sources/rulebooks/` の PDF）の N ページ目で、印刷のページ番号と同じである。
- 「EM21 p.N」は 2021 年の版（`sources/rulebooks/Empires~Rulebook~English~2021.pdf`）の N ページ目である。EM と読み比べると、EM21 は Overlord を今の効果で書き（p.9）、Donate（p.11）と Mountain Pass（p.13）をターンの終わりに行うと書き、Villa で Buy フェイズを離れる時は「Buy フェイズの終わり」の能力が働かないと書く（p.10）。Overlord を除く3つは今の規則より前のもので、下の項のとおり後のエラッタに従う。
- EM は次の札と規則について旧い内容を書く。Overlord、Debt の返し方、Charm、Forum、Groundskeeper、Chariot Race、Capital、Ritual、Tax、Basilica、Colonnade、Defiled Shrine、Mountain Pass、Donate、Gladiator、Opulent Castle、Rocks、Villa。これらは後のエラッタと規則の変更に従う（[ADR 0006](../../adr/0006-current-edition-only.md)）。
- 出典の記号（E22命令、E24負債、E25表、E25持続、E25負債、OL表、OL詳細、BM詳細、PO詳細 など）は [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号)にある。
- 「E22表」は `errata_2022.txt`（2026-05-06 の版）の、札ごとの変更の表である。
- 「21版ページ」は、手元の日本語のドミニオン wiki の2021 年版の表記の変更をまとめたページ（2025-12-21 の版）である。
- 「寄付ページ」は、手元の日本語のドミニオン wiki の「寄付」（Donate）のページ、「無謀なページ」は「無謀な」（Reckless）のページである。どのページもリポジトリに入れない。
- 「W墓標」は、手元に保存した日本語のドミニオン wiki の「墓標」のページである。

エンジンは得点だけを持つ Landmark（Bandit Fort、Fountain、Keep、Museum、Obelisk、Orchard、Palace、Tower、Triumphal Arch、Wall、Wolf Den）と、Overlord、City Quarter、Royal Blacksmith、Sacrifice、Chariot Race、Delve、Windfall、Dominate、Ritual、Wedding、Salt the Earth、Legionary、Advance、Banquet、Debt、Tomb を動かす。Engineer、Forum、Groundskeeper も動く。分割された山と Castle の山では、Settlers、Bustling Village、Patrician、Emporium と8種の Castle が動く。設計は [engine-architecture.md](../../design/engine-architecture.md) の「Overlord と Debt の単位」と「Tomb と Pooka の単位」に、置いたまま使うモデルと性質は [play-in-place.md](../../design/play-in-place.md) にある。
- 「読み」は、出典に直接は書かれず、出典から推した解釈である。コインの記号の中の数字は、EM の札の画像では読めないことがある。そうした数は EM21 の札の画像を高い解像度で読み、項にページを添えた。

## 共通の決まり

### 勝利点トークン

- トークンはプレイヤーの持ち物か、山か Landmark の上にある。枚数はどこにあっても全員に見える。個数に上限はない（EM p.3）。
- プレイヤーのトークンは終了の得点に 1 つ 1 点で足す。札を失っても減らない。
- 「+N 勝利点トークン」は未使用の置き場から取る。山の上に足す分も同じで、プレイヤーの持ち分は減らない（EM p.3）。
- 山や Landmark の上から取る時は、残っている数までである。0 になったら、そこからはもう得られない（EM p.5）。
- Possession のターンでは、操られた人が得る分のトークンは操られた人のものになる（下の Debt の節）。獲得した時の能力は操る人に働くので、その能力が与えるトークンは操る人のものになる（下の「獲得した時と廃棄した時の能力」）。

### Debt

- Debt はトークンで、持っている間はカードも Event も買えない。ほかには何もしない（ゲームの終わりにも何もしない）（EM p.4）。
- コストに Debt のある札か Event を買うと、その数の Debt を受け取る（EM p.4）。理由なく Debt を受け取ることはできず、Debt で過払いはできない（EM p.4）。
- 買わずに獲得した札のコストの Debt は受け取らない（EM p.4 は買う時を条件にする）。Debt を受け取るのはほかに、Capital、Tax の山、Mountain Pass の競りである。
- 1 コインを払うと Debt を1つ返せる。返すことは Buy を使わない（EM p.4）。
- 返せる時: 2024 年の規則の変更で、自分のターンの中ならいつでも返せる（E24負債）。EM p.4 の「Buy フェイズに、財宝を出した後で」は旧い規則である。自分のターンでない時に返す機会を与えていた Capital の文は 2025 年 2 月に外れた（E25負債）。「いつでも」はカードの指示を解決している途中も含む（Q-0021、ユーザーの答え B）。エンジンは、手番のプレイヤーが答える全部の決定（フェイズの決定、窓、カードの決定）で、Debt とコインが 1 以上なら返す手を出す。カードがコインを減らす直前（Poor House）には、返せる時だけ尋ねる決定を置く。相手のプレイヤーの決定（Attack への応答、Moat）では出さない。
- コインと Debt の比べ方: 両方の額が大きいか、一方が大きく他方が等しい時だけ大きい。Debt を書かない額は Debt 0、コインを書かない額はコイン 0 である。コインの計算（Bridge など）は Debt に効かない（EM p.4）。Potion も同じく、比べる側に Potion がある時だけ「以下」に入る（Dominion-Alchemy-Rules p.2、[alchemy.md](alchemy.md)）。
- Possession のターン: 操られた人が受け取るはずのトークンのうち、Debt だけは操る人が受け取る。勝利点トークンなどは操られた人のまま（POトークン、EM p.4、[alchemy.md](alchemy.md) の Possession の項目 10）。操られた人が前から持つ Debt は、そのターンの購入を止める（PO詳細の後の「対策法」の節、93 行目からの読み）。操られた人が前から持つ Debt は、そのターンに返せる（ターンは操られた人のもので、決めるのは操る人）。そのターンに操る人が受け取った Debt は、操る人のターンでないので、そのターンには返せない（PO詳細、POトークン、E24負債 からの読み。直接書いた出典はない）。そのターンに買った札の Debt は操る人が受け取るので、操られた人は（前から Debt を持たなければ）Debt を持たないままで、そのターンにもう一度買える（読み。購入を止めるのは操られた人の Debt で、直接書いた出典はない）。

Q-0007（Overlord の今の文面）と Q-0008（「より安い」と Debt の比べ方）の答えは、上の OL表、OL詳細、BM詳細、EM p.4 にある（[open-questions.md](../open-questions.md)）。

### 分割された山と Castle

- 分割された山は5つある。上 5 枚が安い札、下 5 枚が高い札で始まる。Encampment/Plunder、Patrician/Emporium、Settlers/Bustling Village、Catapult/Rocks、Gladiator/Fortune である（EM p.4）。
- Castle の山は8種を1枚ずつ、安い順に上から重ねる。Humble、Crumbling、Small、Haunted、Opulent、Sprawling、Grand、King's の順である。2人戦では 8 枚（EM p.5）。
- 買うことも獲得することも、一番上の札だけである。下の札は内容を読めるが、出てくるまで対象にできない（EM p.5）。コストを指定して獲得する効果も、一番上の札のコストと種別を見る。
- 山に札が戻ると一番上に載り、下の札はまた対象にできなくなる（EM p.5）。戻し方によっては順が崩れる。
- 山が空なのは、全部の札がなくなった時だけである。上の半分がなくなっても、終了条件や空の山を数える効果には入らない（EM p.5、p.14）。
- 山そのものの種別やコストが要る効果は、山の見出しの札に従う。見出しは、分割された山ではふつう一番上の札と同じ種別で、Castle の山は Victory・Castle である（EM p.5）。そのため Castle の山は Action の山でない。Catapult/Rocks は Action の山である。
- 山を指定する効果（山の上のトークン、Obelisk）は、その山の両方の札に働く（EM p.5、p.13）。
- 同じ山の札でも名前が違えば別の札で、「同じ札」を数える効果では一致しない（EM p.13）。

### Gathering の山

- Farmers' Market、Temple、Wild Hunt は、自分の王国の山の上に勝利点トークンをためる。
- トークンは山に残り、山が空でもためたり取ったりできる（EM p.10、p.11、E22表の下の「サプライにある」の非推奨の項）。

### 獲得した時と廃棄した時の能力

- 「獲得する」は、買った場合を含むあらゆる獲得である。獲得先がどこでも働く。「廃棄する」も、手札、場、山、Supply のどこからの廃棄でも働く。
- 1人に同時にいくつか働く時は、その人が順を選ぶ。任意と強制が混ざっていてもよい。複数の人なら手番の順である（EM p.6）。
- 「あなたの Buy フェイズに獲得した時」は、そのプレイヤー自身のターンの Buy フェイズ中の獲得だけに働く。Possession のターンには、操られた人は何も獲得せず、操る人は自分の Buy フェイズでないので、どちらにも働かない（PO詳細、[alchemy.md](alchemy.md) の Possession の項目 9 からの読み）。
- Possession のターンの獲得した時の能力は、実際に獲得した操る人に働く（PO詳細、[alchemy.md](alchemy.md) の Possession の項目 9）。能力の「あなた」は操る人である。得る勝利点トークンと札は操る人のもので、数える手札と場も操る人のものである。Temple、Crumbling Castle、Grand Castle、Emporium、Sprawling Castle の獲得した時の能力と、Battlefield、Aqueduct の勝利点カードの獲得がその例である。
- 「獲得できたら」で続く部分は、操られた人が何も獲得していないので起きない（Wild Hunt の Estate の側、Dominate、Triumph、Ritual。PO詳細、[alchemy.md](alchemy.md) の Possession の項目 8）。
- Possession のターンに操られた人が自分の札を廃棄すると、廃棄した時の能力（Crumbling Castle、Rocks、Tomb）は操られた人に働く。得る勝利点トークンは操られた人のもので、得るはずの札は操る人がふつうの獲得先に得る（[alchemy.md](alchemy.md) の Possession の項目 7、10、11）。操られた人の Attack（Bandit）で操る人が自分の札を廃棄した時は、能力はいつものとおり操る人に働く（同じ項目 12）。

### Event

- Event は王国の札でなく、場に置かれたままで、誰の山札にも入らない。自分の Buy フェイズに、Buy を1つ使ってコストを払い、効果を行う（EM p.3）。
- 同じ Event は、Buy とコインがあれば何回でも買える。Debt があると買えない（EM p.3、p.4）。
- Event を買うことは札の購入でも獲得でもない。効果の中で札を獲得すれば、それはふつうの獲得である。コストを下げる効果は Event に働かない（EM p.3）。
- 札か Event を買った後は、そのターンに財宝を出せない（EM p.3、p.6）。Villa で Action フェイズに戻り、Buy フェイズに入り直した時は、また出せる（EM p.11）。

### Landmark

- Landmark は買うことも使うこともなく、対局の初めから全員に見え、両方のプレイヤーに働く（EM p.5）。
- 準備で、Arena、Basilica、Baths、Battlefield、Colonnade、Labyrinth は、1人あたり 6 点、2人戦で 12 点のトークンを置く（EM p.5、p.12、p.14）。Aqueduct は Silver と Gold の山に 8 点ずつ、Defiled Shrine は Gathering でない Action の山に 2 点ずつ置く。Obelisk は Action の山を1つ無作為に選ぶ。Tax（Event）は全部の Supply の山に 1 Debt ずつ置く。
- 対局中に働く Landmark と、終了の得点にだけ働く Landmark がある。終了の得点の「持っている札」は、山札、手札、捨て札、場、脇、マットの全部の札である。得点は負になりうる（EM p.12、p.14）。

### すでに動く札との関係

- Attack は Catapult、Enchantress、Legionary の3つだけで、Moat が働くのはこれだけである。相手の手札や山札に手を出す Gladiator と Haunted Castle は Attack でない。
- Throne Room と Royal Carriage は札の指示をもう一度たどる。選ぶ部分は毎回選ぶ。Royal Carriage は、場に残った Action の使用の後だけ呼べるので、自分を廃棄した Engineer、Farmers' Market、Small Castle と、脇に移った Encampment には使えない。
- Outpost の追加ターンは自分の次のターンである。「次の自分のターンまで」の Enchantress はそこで終わり、Donate もそこで行う。Baths と Labyrinth はターンごとに数える。
- Possession のターン: 獲得する札と Debt は操る人へ行く。勝利点トークンは、獲得した時の能力が与える分が操る人へ行き、ほかは操られた人に残る（上の各節）。
- 置いたまま使う札が扱える Empires の Action は、次のとおりである（[dark_ages.md](dark_ages.md)、[adventures.md](adventures.md)、[menagerie.md](menagerie.md)）。一番上に出ている札だけが選べる。Duration、Command、コストに Debt のある札は、どれも扱えない。
  - Way of the Mouse（2 か 3 コイン）: Encampment、Patrician、Settlers、Chariot Race、Farmers' Market、Gladiator、Catapult。分割された山の札も脇に置けると読む。
  - Band of Misfits と Inheritance（4 コイン以下）: Way of the Mouse の行の札の全部と、Sacrifice、Temple、Villa。
  - Overlord（5 コイン以下）: Band of Misfits の行の札の全部と、Forum、Groundskeeper、Legionary、Wild Hunt、Emporium、Bustling Village、Crown、Small Castle。
- 置いたまま使う使用は獲得でないので、その札の獲得した時の能力は働かない。

## 王国の札（分割されない山）

### Archive（コスト 5、Action・Duration、EM p.7）

- +1 Action。山札の上から 3 枚を裏向きで脇に置き、自分は見てよい。そのうち1枚をすぐ手札に入れ、次の自分の2回のターンの始めにも1枚ずつ入れる。どれを入れるかは毎回自分が選び、入れること自体は必須である。
- 山札と捨て札で 3 枚に足りなければ、ある分だけ置く。脇の札がなくなったターンの Clean-up で Archive を捨てる。1枚も置けなければ使ったターンに捨てる（EM p.7）。
- 使用ごとに脇の組は別である。Archive が2枚、または Throne Room や Crown で2回使うと2組になり、次のターン以降は組ごとに1枚ずつ入れる（EM p.7）。Duration を直接使った札は一緒に場に残る。
- 見え方: 脇の札の枚数は公開、中身は持ち主だけ。手札に入れる札も相手には見えない。Possession のターンには、操る人が操られた人の脇の札を見て選ぶ（PO詳細からの読み）。
- Royal Carriage は、場の Archive を使い直せば組が1つ増える。Band of Misfits、Overlord、Inheritance、Way of the Mouse は Duration を使えないので Archive を扱わない（E25表）。

### Capital（コスト 5、Treasure、EM p.7）

- +6 コイン、+1 Buy。この札を場から捨てる時に 6 Debt を受け取る（EM p.7、E25負債）。EM p.7 の、受け取った直後に返す機会は今の文面にない。手番中ならいつでも返せるので、Clean-up で残ったコインがあれば返せる（E24負債、E25負債、ユーザーの回答、2026-12-24）。Herbalist で山札の上に置く時も、いったん場から捨てるので Debt を受け取る（薬草商のページ）。実装は、Capital を捨てた後に返す手を出せる決定が必要である。
- 場から捨てない時（場から廃棄するなど）は Debt を受け取らない。捨てる札1枚につき1回だけで、Crown で2回使っても 6 Debt である（EM p.7）。
- Way は使えない（Action でない）。Possession のターンには、Debt は操る人が受け取る（上の Debt の節からの読み）。

### Chariot Race（コスト 3、Action、EM p.8）

- +1 Action。1枚引いて公開する。左隣は山札の上の札を公開し、戻す。自分の札のコストが大きければ +1 コインと勝利点トークン1つ（E25表、EM p.8）。
- EM p.8 の「公開して手札に加える」は旧い書き方で、今は引くことなので、引く枚数を変える効果が先に働く（E25表の備考）。-1 Card のトークンがあれば1枚も引かず、自分は公開する札がない。左隣の公開は行い、コインとトークンは得ない。
- 同じコストは「大きい」でない。コストは Debt と Potion も比べる（EM p.8）。その時点のコスト（値引き後）を使う。どちらかに公開する札がなければ、大きくない（EM p.8）。
- 公開は全員に見える。Attack でないので Moat は働かない。

### Charm（コスト 5、Treasure、E22表、EM p.8）

- 使う時に選ぶ: +1 Buy と +2 コイン、または、このターン次に札を獲得した時、それとコストが同じで名前の違う札を1枚獲得してもよい（E22表）。
- 2つ目は獲得した後に働くので、Charm で得る札は元の札より後になる。EM p.8 の「先に獲得する」は、購入を条件にした旧い規則である。
- 「次に」の1回で使い切り、獲得しないことを選んでも残らない。複数の Charm は同じ獲得にそれぞれ働き、得る札どうしは同じ名前でもよい（EM p.8）。順は持ち主が選ぶ。
- コストは Debt と Potion を含めて完全に一致する必要がある（EM p.8）。当てはまる山がなければ何もない。
- Crown などで2回使うと、選択は2回で、別々に選べる。
- Possession のターンに操られた人が2つ目を選んでも、操られた人は何も獲得しないので働かない（読み）。

### City Quarter（コスト 8 Debt、Action、EM p.8）

- +2 Actions。手札を公開し、その中の Action の札の枚数だけ引く。種別に Action を含む札は全部数える（EM p.8）。数えた後で引くので、引いた札は数えない。
- 手札の公開は全員に見え、引いた札は本人だけに見える。

### Crown（コスト 5、Action・Treasure、EM p.8）

- 自分の Action フェイズなら、手札の Action を1枚選んで2回使ってもよい。自分の Buy フェイズなら、手札の Treasure を1枚選んで2回使ってもよい（EM p.8）。どちらでもない時は何もしない。
- 使い方ではなくフェイズで決まる。Action フェイズに Treasure を使える効果で Crown を使っても、Action を2回使う（EM p.8）。2回の使用は Action の残り回数を使わない。
- Crown で Crown を使うと、2枚の札をそれぞれ2回使える（EM p.8）。
- Duration を使った時は、Throne Room と同じ持続の規則になる（[seaside.md](seaside.md)、E25持続）。
- Action フェイズの Crown は Royal Carriage で使い直せ、手札の Action をもう1枚選ぶ。Buy フェイズの使用も Action の札の使用なので、Way と Enchantress が働く（EM p.9、[menagerie.md](menagerie.md) の一般の規則）。
- Band of Misfits は Crown（コスト 5）を「より安い」に入れないが、Overlord は選べる。Buy フェイズに Overlord は使えないので、Treasure の側は使えない（EM p.10）。
- Buy フェイズの Crown は選択があるので、「財宝を全部出す」で自動に使わないのがよい（読み）。

### Enchantress（コスト 3、Action・Attack・Duration、EM p.9）

- 次の自分のターンまで、相手がそれぞれ自分のターンで最初に使う Action の札は、その札の指示の代わりに +1 Card と +1 Action になる。次の自分のターンの始めに 2 枚引く。
- Moat などの反応は Enchantress を使った時に決める（EM p.9）。影響を受けない相手には働かない。
- 置き換えるのは使用の指示だけで、区切り線の下の能力は働く（EM p.9）。今の Groundskeeper は使用の指示で勝利点の効果を登録するので、置き換えられると得られない（E22表と `errata_2022.txt` の場にある間の効果の節。EM p.9 の例は旧い）。
- 前のターンから働いている効果（Archive など）は影響されない。複数の Enchantress があっても、各ターンの最初の1回だけである（EM p.9）。
- 置き換えられた使用も1回の使用で、Action を1つ使う。置き換えられた Duration は次のターンの効果を登録しないので、そのターンの Clean-up で捨てる（読み）。
- Throne Room を置き換えると、札を2回使うことは起きない。Band of Misfits や Overlord が最初なら、山の札を選ばない。Inheritance の Estate の使用も Action の使用である。Buy フェイズの Crown にも働く（EM p.9）。
- Way がある時は、置き換えか Way のどちらかを選んで適用できる（Dominion-Menagerie-Rules、`ruling_2023_overwrite_rewrite.txt`）。
- Possession のターンも、操られた人のターンなので働く（読み）。
- Duration Attack を Throne Room などで2回使うと、使用ごとに反応を決める（EM p.9 と一般の規則からの読み）。

### Engineer（コスト 4 Debt、Action、EM p.9）

- コスト 4 以下の札を1枚獲得する。その後、Engineer を廃棄してもよい。廃棄したら、コスト 4 以下の札をもう1枚獲得する（EM p.9、数は無謀なページ）。2枚は同じ名前でもよい。
- コストに Debt か Potion のある札は獲得できない（EM p.9）。対象がなければ獲得は起きないが、廃棄はできる。
- 廃棄が失敗すれば2枚目はない。Throne Room で2回使う時、1回目に廃棄すると2回目は1枚だけ、1回目に残して2回目に廃棄すると合わせて3枚になる。
- Debt のコストなので Band of Misfits、Overlord、Inheritance、Way of the Mouse は扱わない。

### Farmers' Market（コスト 3、Action・Gathering、EM p.9）

- +1 Buy。自分の山に勝利点トークンが 4 以上あれば、全部取り、この札を廃棄する。そうでなければ 1 つ足し、山の上の数だけコインを得る。
- 1人が続けて使えば +1、+2、+3、+4 コイン、次が 4 点の回収で、また +1 コインに戻る。回収の回はコインがない（EM p.9）。回数は山で数えるので、両方のプレイヤーの使用が進める。
- 山が空でも働く（EM p.9）。廃棄に失敗しても（Overlord で使った場合など）トークンは取る。
- Throne Room の1回目で回収して廃棄すると、2回目は山に 1 を足して +1 コインになる。
- Way of the Mouse の脇の札にした場合は Q-0091。

### Forum（コスト 5、Action、E22表、EM p.9）

- +3 Cards、+1 Action、手札を 2 枚捨てる（手札が足りなければある分）。
- この札を獲得した時に +1 Buy（E22表。EM p.9 の購入を条件にする形は旧い）。自分のターンでない獲得の +1 Buy は使い道がない。
- 捨てた札は、相手には枚数と一番上の札だけが見える（Q-0009、[turn-structure.md](../turn-structure.md) の手順 8.3）。引いた札は本人だけに見える。

### Groundskeeper（コスト 5、Action、E22表、EM p.9）

- +1 Card、+1 Action。このターン、自分が勝利点カードを獲得するたびに勝利点トークンを1つ得る（E22表）。
- 効果は使用で登録する。札が場を離れても残り、使用の回数だけ重なる。Throne Room や Crown で2回使うと1回の獲得で 2 点になる。EM p.9 の「場にある間」は旧い。
- 置いたまま使う使用（Overlord、Band of Misfits、Inheritance、Way of the Mouse は対象のコストなら）でも働く。
- Possession のターンに操られた人が使うと、その人は何も獲得しないので得られない（読み）。

### Legionary（コスト 5、Action・Attack、EM p.9）

- +3 コイン（EM21 p.9）。手札の Gold を1枚公開してもよい。公開したら、相手は手札が 2 枚になるまで捨て、その後 1 枚引く。
- Moat などの反応は、Gold を公開するか決める前に行う（EM p.9）。
- 相手の手札がもともと 2 枚以下でも、捨てずに 1 枚引くと読む。捨てる札は相手が選ぶ。相手が何枚かを捨てた時、もう一方には枚数と一番上の札だけが見える（Q-0009、[turn-structure.md](../turn-structure.md) の手順 8.3）。引いた札は本人だけに見える。
- Throne Room で2回使うと、毎回 Gold の公開を決める。2回とも公開すると、相手は 2 枚に減らして 1 枚引き、また 2 枚に減らして 1 枚引くので 3 枚になる。

### Overlord（コスト 8 Debt、Action・Command、EM p.10、OL詳細）

- 使うと、Supply の山の一番上の札から、Action で、Command でも Duration でもなく、コストが 5 コイン以下の札を1枚選び、その札を山に置いたまま使う（OL表、E25表、E19表）。
- コストに Potion か Debt がある札は「5 コイン以下」に入らない。比べる相手は「5 コイン、Potion なし、Debt なし」以下である（OL詳細）。
- 選べる札の範囲と、置いたまま使うことの意味は、Band of Misfits と同じである（OL詳細）。[dark_ages.md](dark_ages.md) の Band of Misfits の項のうち、コストの比べ方を除く全部がそのまま当てはまる。違いは、Band of Misfits が「この札より小さい」で比べ、Overlord が「5 コイン以下」で比べることだけである。そのため Overlord は 5 コインの札（Royal Carriage など）を選べ、コストを下げる効果は Overlord の選べる範囲を広げるだけである（OL表、BM表、OL詳細）。
- EM p.10 の旧い規則（選んだ札に場を離れるまでなる。自分を動かす指示は Overlord を動かす。Throne Room で何回か使っても1回目に選んだ札のまま）は、2019 年のエラッタの前のものである（E19表、OL表の下のエラッタの注）。今は、選んだ札は Supply に残り、自分を動かす指示は失敗し、Overlord は動かない。Encampment に当たる札を選んでも Overlord は山に戻らない（OLコメント）。
- Throne Room などで何回か使う時は、使うたびに選び直す（OL詳細が BM詳細 を指す）。
- 場を離れる時は Band of Misfits と同じで、選んだ札が場を離れたはずの Clean-up まで残る（OL詳細が BM離れ を指す）。入れ子になった時に外側の Overlord が残るかは、E19持続 の最後の段落（Throne Room の類が Command を使い、その Command が Duration を場に出さずに使う時、Duration を直接使っていない札は使ったターンの Clean-up で捨てる）で決まる。今の規則でもこの形は起きる。Overlord が Supply の Throne Room を選び、その Throne Room が手札の Overlord を使い、手札の Overlord がもう一度 Supply の Throne Room を選び、その Throne Room が手札の Duration を使う。手札の Overlord は Duration を直接使った Throne Room の代わりに残り、外側の Overlord は、選んだ Throne Room が Duration を直接使っていないので、このターンの Clean-up で捨てる（E19持続、BM離れ、DA p.5）。モデルの `Commands` の実行はこの形に届き、性質 P4 がこの答えと手順の結果を比べる（[play-in-place.md](../../design/play-in-place.md)）。

### Royal Blacksmith（コスト 8 Debt、Action、EM p.10）

- +5 Cards。手札を公開し、Copper を全部捨てる（任意でない）。引いた Copper も前からの Copper も捨てる（EM p.10）。
- 山札と捨て札が足りなければ、引ける分だけ引いて公開する。
- 公開した手札と捨てた札は全員に見える。

### Sacrifice（コスト 4、Action、EM p.10）

- 手札を1枚廃棄する（手札があれば必須）。Action なら +2 Cards と +2 Actions、Treasure なら +2 コイン、Victory なら勝利点トークン2つ。複数の種別を持つ札は全部得る。どれでもない札は何もない（EM p.10）。
- 廃棄で働く能力（Crumbling Castle、Rocks）が先に終わり、その後で種別の分を得る。
- Curse を廃棄しても何も得ない。手札がなければ何も起きない。

### Temple（コスト 4、Action・Gathering、EM p.10）

- 勝利点トークン1つ。手札から、名前の違う札を 1 枚から 3 枚廃棄する。その後、Temple の山に 1 点足す（EM p.10）。
- この札を獲得した時、Temple の山のトークンを全部取る。
- 手札があれば 1 枚は必須である。手札がなければ廃棄せず、山への追加はする。山が空でも足す（EM p.10）。
- 廃棄は同時である。

### Villa（コスト 4、Action、EM p.11）

- +2 Actions、+1 Buy、+1 コイン（コインの数は無謀なページ）。
- この札を獲得した時、手札に移し、+1 Action を得る。自分の Buy フェイズなら、Action フェイズに戻る（EM p.11）。断れない。
- Villa で Action フェイズに戻る時も、その Buy フェイズの終わりに働く能力は働く（E22表と同じページの「購入フェイズの終了時」の効果の節）。たとえば Wine Merchant は、条件を満たせばこの時にも捨てられる。
- Action フェイズに戻った後、もう一度 Buy フェイズに入る。Buy フェイズの始めの能力（Arena など）はまた働き、財宝もまた出せる。ターンの始めの能力は繰り返さない（EM p.11）。何回でも起きる。
- Action フェイズの獲得（Engineer など）なら、手札と +1 Action だけである。相手のターンの獲得なら、+1 Action は使えない（EM p.11）。Night フェイズの獲得は Buy フェイズでないので戻らない（読み）。
- 買うのに Buy を1つ使うので、手札の Villa の +1 Buy で次を買う（EM p.11）。
- Possession のターンに操られた人が獲得しようとすると、操る人が獲得し、操る人の手札に移る（PO詳細）。操る人の Buy フェイズでないので、フェイズは戻らない（読み）。

### Wild Hunt（コスト 5、Action・Gathering、EM p.11）

- 一方を選ぶ: +3 Cards し、Wild Hunt の山に 1 点足す。または Estate を1枚獲得し、獲得できたら山のトークンを全部取る。
- Estate の山が空でも選べるが、何も得ない。Wild Hunt の山が空でも働く（EM p.11）。

## 分割された山

### Encampment（コスト 2、Action、EM p.8）

- +2 Cards、+2 Actions。手札の Gold か Plunder を公開してもよい。公開しなければ、この札を脇に置き、Clean-up の始めに山に戻す（EM p.8）。
- 戻すと山の一番上に載り、Plunder をまた覆う（EM p.8、p.5）。
- 脇に移せなかった時（Throne Room の2回目、置いたままの使用）は、移さないし戻さない。Throne Room の1回目で脇に置いたら、2回目で公開しても戻る。1回目で公開し2回目でしなければ脇に置く（読み）。
- 脇の札は場にないので、Emporium の場の枚数に入らない。公開した札は全員に見える。

### Plunder（コスト 5、Treasure、EM p.10）

- +2 コイン、勝利点トークン1つ。使うたびに得る（EM p.10）。

### Patrician（コスト 2、Action、EM p.10）

- +1 Card、+1 Action。山札の上の札を公開し、コストが 5 以上なら手札に入れる。そうでなければ戻す。
- 「5 以上」はコインの部分で見る。Debt だけのコストは 5 以上でなく、Fortune は 5 以上である（EM p.10）。

### Emporium（コスト 5、Action、EM p.8）

- +1 Card、+1 Action、+1 コイン（EM21 p.8）。
- この札を獲得した時、自分の場に Action の札が 5 枚以上あれば、勝利点トークン2つ。
- 数えるのは、このターンに使った Action、前のターンから残る Duration、呼んだ Reserve である（EM p.8）。Action である Treasure（Crown）も数える。置いたまま使う札の先の札は数えない。

### Settlers（コスト 2、Action、EM p.10）

- +1 Card、+1 Action。自分の捨て札を見て、Copper を1枚公開して手札に入れてもよい。
- Copper がないと分かっていても見られる（EM p.10）。見るのは本人（と操る人）だけで、取った Copper は公開する。

### Bustling Village（コスト 5、Action、EM p.7）

- +1 Card、+3 Actions。捨て札を見て、Settlers を1枚公開して手札に入れてもよい。
- Settlers がないと分かっていても見られる（EM p.7）。捨て札を探すのは本人（と操る人）だけで、取った Settlers は公開する。

### Catapult（コスト 3、Action・Attack、EM p.7）

- +1 コイン（EM21 p.7）。手札を1枚廃棄する。コストが 3 以上なら相手は Curse を獲得する。Treasure なら相手は手札が 3 枚になるまで捨てる。両方当てはまれば両方で、順は Curse、捨て札の順（EM p.7）。
- 手札がなければ何も起きない（EM p.7）。「3 以上」はコインの部分で見る。Curse の山が空なら Curse はない。
- 廃棄で働く能力が先に解決する（Rocks の Silver など）。
- Moat などの反応は使った時に決める。反応した相手はどちらも受けない。
- 見え方: 廃棄した札と獲得した Curse は全員に見える。相手が何枚かを捨てた時、使った側には枚数と一番上の札だけが見える（Q-0009、[turn-structure.md](../turn-structure.md) の手順 8.3）。

### Rocks（コスト 4、Treasure、EM p.10）

- +1 コイン。この札を獲得した時か廃棄した時、Silver を1枚獲得する。自分の Buy フェイズなら山札の上に、それ以外なら手札に、捨て札置き場を通さず直接獲得する（21版ページ。EM p.10 は得てから移す書き方）。
- Possession のターン: 操る人が Rocks を獲得すると、Silver は操る人の手札に入る。操られた人が Rocks を廃棄すると、Silver は操る人の捨て札に行く（上の「獲得した時と廃棄した時の能力」からの読み）。
- 相手のターンは自分の Buy フェイズでないので手札に入る（EM p.10）。Silver の山が空なら何もない。

### Gladiator（コスト 3、Action、EM p.9）

- +2 コイン（EM21 p.9）。手札の札を1枚公開する。左隣は、手札の同じ名前の札を公開してもよい。公開されなければ、+1 コインを得て、Gladiator の山の Gladiator を1枚廃棄する（EM p.9。EM の Supply という限定は、E25表と同じページの「サプライにある」の表記を外す節で外れた）。
- 左隣は持っていても公開しなくてよい。自分の手札がなければ公開できず、相手も公開できないので、後半が起きる（EM p.9）。
- 廃棄するのは Gladiator の山の一番上が Gladiator の時だけである。なくなっていれば廃棄はないが、+1 コインは得る（EM p.9）。廃棄した人は自分（Tomb は自分に働く）。
- Attack でないので Moat は働かない。公開は両方に見える。相手が公開しなかったことは、持っていないことを意味しない。
- Way of the Mouse の脇の札にした場合は Q-0091。

### Fortune（コスト 8 と 8 Debt、Treasure、EM p.9）

- +1 Buy。使う時、このターンにまだコインを2倍にしていなければ、いま持つコインを2倍にする（EM p.9）。
- この札を獲得した時、自分の場の Gladiator の数だけ Gold を獲得する。Gold が足りなければある分。
- 2倍はターンに1回だけで、Crown で2回使っても、2枚目の Fortune でもしない。+1 Buy は毎回得る（EM p.9）。
- 出す順でコインが変わるので、「財宝を全部出す」で自動に使わないのがよい（読み）。
- 買うには 8 コインを払い 8 Debt を受け取る。コストを指定する獲得は、Debt があるので「以下」に入らない。

## Castle

8 種を1枚ずつ、安い順に重ねた1つの山である（上の「分割された山と Castle」、EM p.5、p.7）。「Castle の数」は、持っている札のうち種別に Castle を含むものの枚数で、数える札自身を含む（EM p.7）。

### Humble Castle（コスト 3、Treasure・Victory・Castle、EM p.5）

- Treasure として使うと +1 コイン。終了の得点は、持っている Castle 1 枚につき 1 点。

### Crumbling Castle（コスト 4、Victory・Castle、EM p.5）

- 1 点。この札を獲得した時か廃棄した時、勝利点トークン1つと Silver 1 枚を得る。Silver の獲得先はふつうの捨て札である。Silver の山が空でもトークンは得る。
- Salt the Earth で Supply から廃棄すると、廃棄したプレイヤーが得る（EM p.12）。

### Small Castle（コスト 5、Action・Victory・Castle、EM p.5）

- 2 点。この札か手札の Castle を1枚廃棄する（廃棄できる札があれば必須）。廃棄したら、山の一番上の Castle を獲得する（EM p.7）。
- どちらを廃棄するかは自分が選ぶ。場から移った後の2回目の使用や、置いたままの使用では、この札は選べない（札が動いたら追えない規則からの読み）。手札に Castle がなければ何もない。
- コスト 5 なので、一番上にある間は Overlord が選べ、Band of Misfits は選べない。

### Haunted Castle（コスト 6、Victory・Castle、EM p.5）

- 2 点。自分のターンにこの札を獲得した時、Gold を1枚獲得し、手札が 5 枚以上ある相手は手札の 2 枚を山札の上に置く。
- 買いでなくても働く（EM p.7）。Attack でないので Moat は働かない。置く札と順は相手が選び、相手にしか見えない。Gold の山が空でも後半は起きる。
- 自分のターンでない獲得では何もない。Possession のターンは操る人の獲得で、操る人のターンでないので何もない（読み）。

### Opulent Castle（コスト 7、Action・Victory・Castle、EM p.5）

- 3 点。手札の勝利点カードを好きな枚数（0 枚も可）捨てて公開し、1 枚につき +2 コイン（21版ページ）。
- 捨てた札は全部、全員に見える（21版ページ）。

### Sprawling Castle（コスト 8、Victory・Castle、EM p.5）

- 4 点。この札を獲得した時、Duchy 1 枚か Estate 3 枚を獲得する。
- どちらも山の残りによらず選べ、ある分だけ獲得する（EM p.7）。

### Grand Castle（コスト 9、Victory・Castle、EM p.5）

- 5 点。この札を獲得した時、手札を公開し、手札と場の勝利点カード 1 枚につき勝利点トークン1つを得る（EM p.7）。
- 手札の公開は全員に見える。

### King's Castle（コスト 10、Victory・Castle、EM p.5）

- 終了の得点は、持っている Castle 1 枚につき 2 点。自分を含む。

## Event

共通の決まりは上の「Event」にある。

### Advance（コスト 0、Event、EM p.11）

- 手札の Action を1枚廃棄してもよい。廃棄したら、コスト 6 以下（EM21 p.11）の Action を1枚獲得する。廃棄しなければ何もない（EM p.11）。
- 獲得できる札は、コストに Debt や Potion がなく、一番上が Action の山の札である。当てはまる札があれば獲得は必須である。

### Annex（コスト 8 Debt、Event、EM p.11）

- 自分の捨て札を見て、5 枚まで選んで残し、ほかを全部山札に入れてシャッフルする。その後 Duchy を1枚獲得する。
- Duchy の山が空でもシャッフルする。選んだ札は捨て札に残る（EM p.11）。残す札の並びは選べないと読む（ユーザーの回答は「おそらく」、2026-12-23）。Duchy は捨て札に入るので山札には混ざらない。
- 中身を見るのは本人（と操る人）だけで、相手には残した枚数が分かる。捨て札の一番上は公開なので、それが残ったかどうかも分かる。一番上の種類が全部山札に入った時は、新しい一番上を残した札から乱数で決める（Q-0004 の決まり）。

### Banquet（コスト 3、Event、EM p.11）

- Copper を 2 枚獲得し、その後、勝利点カードでないコスト 5 以下（EM21 p.11）の札を1枚獲得する。
- Copper の山が空でも後の獲得はする（EM p.11）。

### Conquest（コスト 6、Event、EM p.11）

- Silver を 2 枚獲得し、このターンに獲得した Silver 1 枚につき勝利点トークン1つを得る。
- この2枚も、前の獲得も数える。獲得できなかった分は数えない（EM p.11）。このターンの獲得の記録が要る。
- Possession のターンは操る人が獲得するので、操られた人は得ない（読み）。

### Delve（コスト 2、Event、EM p.11）

- +1 Buy し、Silver を1枚獲得する。使った Buy が戻る（EM p.11）。Silver がなくても +1 Buy する。

### Dominate（コスト 14、Event、EM p.11）

- Province を1枚獲得する。獲得できたら勝利点トークン9つ。Province の山が空なら何もない（EM p.11）。

### Donate（コスト 8 Debt、Event、E22表、寄付ページ）

- 次の自分のターンの始めに、ほかの始めの効果より前に行う: 山札と捨て札を全部手札に加え、手札から好きな枚数を廃棄し、残りの手札を全部山札に混ぜてシャッフルし、5 枚引く。EM p.12 の「ターンの間に行う」は旧い。
- 廃棄は同時である。場の Duration、マット、脇の札は手札に入らない。廃棄で働く能力は引く前に解決する（EM p.12）。廃棄で得た札が捨て札にあれば、そのまま残る。手札に入った札（Rocks の Silver など）は一緒に混ぜる。
- 2 回買うと 2 回行う。次のターンが来ないまま対局が終われば何も起きない。次の自分のターンが追加ターンでも、そのターンに行う。
- Possession のターンに当たった時は、操る人が廃棄を選び、廃棄した札はターンの終わりに戻る（寄付ページ、PO詳細）。
- 見え方: 廃棄した札は全員に見え、手札と山札の中身は本人だけが見る。

### Ritual（コスト 4、Event、E25表、EM p.12）

- Curse を1枚獲得する。獲得できたら、手札を1枚廃棄し（手札があれば必須）、そのコストの 1 コインにつき勝利点トークン1つを得る。
- コストは廃棄する時の、ふつうの廃棄と同じ数え方である（E25表）。Debt と Potion の部分は数えない（EM p.12）。
- Curse の山が空なら何もない（EM p.12）。Possession のターンは、操られた人が獲得していないので廃棄もない（読み）。

### Salt the Earth（コスト 4、Event、EM p.12）

- 勝利点トークン1つ。Supply の山の一番上の勝利点カードを1枚廃棄する（対象があれば必須）。
- Castle の山の一番上も、分割された山の上の札が勝利点カードならそれも選べる。廃棄で働く能力は買った人が行う（EM p.12）。Tomb も働く（EM p.14）。
- 廃棄は獲得でない。Mountain Pass は起きない（EM p.13）。山が空になれば終了条件に入る。

### Tax（コスト 2、Event、E22表、EM p.12）

- 準備: Supply の全部の山（基本の札を含む）に 1 Debt を置く（EM p.12）。
- 買うと、山を1つ選び、2 Debt を足す。すでに Debt があってもよい。空の山も選べると読む。
- プレイヤーが自分の Buy フェイズに札を獲得した時、その札の山の Debt を全部受け取る（E22表）。EM p.12 の「買った人が取る」は旧い。ほかの時の獲得では山に残る。
- Possession のターンには、操られた人は獲得せず、操る人の Buy フェイズでもないので、山に残る（読み）。
- 山の上の Debt は全員に見える。

### Triumph（コスト 5 Debt、Event、EM p.12）

- Estate を1枚獲得する。獲得できたら、このターンに獲得した札 1 枚につき勝利点トークン1つを得る。Estate も数える。Event は札でないので数えない（EM p.12）。
- Estate の山が空なら何もない（EM p.12）。Possession のターンは、操られた人が獲得していないので得ない（読み）。

### Wedding（コスト 4 と 3 Debt、Event、EM p.12）

- 勝利点トークン1つを得て、Gold を1枚獲得する。Gold がなくてもトークンは得る（EM p.12）。

### Windfall（コスト 5、Event、EM p.12）

- 自分の山札と捨て札がどちらも空なら、Gold を 3 枚獲得する。足りなければある分（EM p.12）。どちらかに札があれば何もない。

## Landmark

共通の決まりと準備は上の「Landmark」にある。「得る」は勝利点トークン、「失う」は終了の得点から引くことである。

### Aqueduct（Landmark、EM p.12）

- 準備: Silver と Gold の山に 8 点ずつ。
- Treasure を獲得した時、その山の上の 1 点を Aqueduct に移す。勝利点カードを獲得した時、Aqueduct の点を全部得る。
- 両方の種別を持つ札（Humble Castle）は、順を選べる（EM p.12）。点のない山からは移らない。Silver と Gold 以外の Treasure の山に Defiled Shrine の点がある時（Crown の山）も移ると読む。

### Arena（Landmark、EM p.12）

- 準備: 2人戦で 12 点。
- 自分の Buy フェイズの始めに、手札の Action を1枚捨ててもよい。捨てたら Arena から 2 点得る。
- Villa で Buy フェイズに入り直せば、毎回使える（EM p.12）。点がなくなった後に捨てても何も得ないと読む。捨てた札は見える。

### Bandit Fort（Landmark、EM p.12）

- 終了時、持っている Silver と Gold 1 枚につき 2 点失う（EM p.12）。

### Basilica（Landmark、E22表、EM p.12）

- 準備: 2人戦で 12 点。
- 自分の Buy フェイズに札を獲得した時、使っていないコインが 2 以上あれば、2 点得る（E22表）。コストを払った後の残りで見る。EM p.12 の「買った時」は旧い。
- 買い以外の獲得（Event の効果など）でも、Buy フェイズ中なら働く。

### Baths（Landmark、EM p.13）

- 準備: 2人戦で 12 点。
- 自分のターンを、何も獲得せずに終える時、2 点得る。獲得の仕方は問わない（EM p.13）。
- 札を獲得しない Event の購入は、獲得に数えない。Possession のターンは、操られた人が何も獲得しないので得る（読み）。

### Battlefield（Landmark、EM p.13）

- 準備: 2人戦で 12 点。
- 勝利点カードを獲得した時（方法を問わない）、2 点得る（EM p.13）。

### Colonnade（Landmark、E22表、EM p.13）

- 準備: 2人戦で 12 点。
- 自分の Buy フェイズに Action の札を獲得した時、同じ名前の札が自分の場にあれば、2 点得る（E22表）。
- 同じ山でも名前が違えば同じ札でない（EM p.13）。Overlord や Band of Misfits が置いたまま使った札の名前は、場の札の名前にならない（[dark_ages.md](dark_ages.md)）。

### Defiled Shrine（Landmark、E22表、EM p.13）

- 準備: Gathering でない Action の山に 2 点ずつ。分割された山は見出しの種別で決め、山に 2 点である（Catapult/Rocks も対象、Castle は対象でない）。
- Action の札を獲得した時（誰のターンでも）、その札の山の 1 点を Defiled Shrine に移す。自分の Buy フェイズに Curse を獲得した時、Defiled Shrine の点を全部得る（E22表）。EM p.13 の「Curse を買った時」は旧い。
- Temple を獲得した時の能力と同じ獲得で働くなら、順を選べる（EM p.6）。

### Fountain（Landmark、EM p.13）

- 終了時、Copper が 10 枚以上あれば 15 点。それより多くても 15 点である（EM p.13）。

### Keep（Landmark、EM p.13）

- 終了時、名前の違う Treasure ごとに、相手より多く持つか、並んで最多なら 5 点。同数なら両者が得る（EM p.13）。
- 自分が1枚も持たない Treasure は数えないと読む。

### Labyrinth（Landmark、EM p.13）

- 準備: 2人戦で 12 点。
- 自分のターンに 2 枚目の札を獲得した時、2 点得る。1 ターンに1回である（EM p.13）。
- 相手のターンの獲得は数えない。Possession のターンは、誰も得ない（操られた人は獲得せず、操る人のターンでない。読み）。

### Mountain Pass（Landmark、E22表、EM p.13）

- この対局で最初に Province を獲得した時に、競りを1回行う。獲得者の左隣から始め、獲得者を最後に、各自が1回ずつ、降りるか前より高い Debt の額を言う。上限は 40 Debt。最高額の人は、言った額の Debt を受け取り、勝利点トークン8つを得る。全員が降りれば何もない（E22表、EM p.13）。
- 競りは獲得の時に起きる。EM p.13 の「そのターンの後」は旧い。同じ獲得で働くほかの能力とは、獲得者が順を選ぶ（EM p.6 の同時の決まり。Q-0092）。
- Possession のターンに最初の Province の獲得が起きる時は、獲得者が操る人なので、競りは操られた人から始まり、操る人で終わる。操られた人の額は操る人が決める（PO詳細）。操られた人が競り落とすと、Debt は操る人が受け取り、勝利点トークン8つは操られた人に残る（EM p.4、[alchemy.md](alchemy.md) の Possession の項目 10）。
- 獲得の方法は問わない。Salt the Earth の廃棄で山が減っていても、最初の獲得が対象である（EM p.13）。競りの額は全員に見える。

### Museum（Landmark、EM p.13）

- 終了時、名前の違う札 1 種につき 2 点。

### Obelisk（Landmark、EM p.13）

- 準備: Action の山を1つ無作為に選ぶ。全員に見える。Ruins の山がある対局では、それも選ばれうる（EM p.13）。
- 終了時、その山の札 1 枚につき 2 点。分割された山なら両方の札を、Ruins の山なら5種の全部を数える（EM p.13）。
- Action の山がない王国では、どの山も選ばず、点はない（読み）。

### Orchard（Landmark、EM p.14）

- 終了時、3 枚以上持つ Action の札の名前ごとに 4 点。6 枚以上でも 1 回である（EM p.14）。

### Palace（Landmark、EM p.14）

- 終了時、Copper、Silver、Gold の組 1 つにつき 3 点。組の数は3つの枚数の最小である。

### Tomb（Landmark、EM p.14）

Landmark で、買うものでも使うものでもない。対局の初めから終わりまで、両方のプレイヤーに働く。

- 札を1枚廃棄するたびに、廃棄したプレイヤーが勝利点トークンを1つ得る（EM p.14）。断れない。トークンは終了の得点に足す。
- 廃棄したプレイヤーは、廃棄の指示に従ったプレイヤーである。誰のターンか、誰の札の指示か、誰の札かによらない（EM p.14、W墓標）。Bandit で財宝を廃棄した相手は、自分でトークンを得る。Bandit を使った人は得ない。
- Supply の札の廃棄でも得る（EM p.14、W墓標）。受け入れる札で Supply の札を廃棄するのは Salt the Earth である。
- 何枚かを一度に廃棄したら、枚数だけ得る（W墓標）。全部が廃棄置き場へ動いた後で、1枚ごとに働く（Dominion-Rules-DarkAges の PDF 3 ページ目、6 ページ目）。
- 廃棄した札が廃棄置き場を離れても、得たトークンは減らない（W墓標）。
- Possession のターン: 操られた人が自分の札を廃棄すると、操られた人がトークンを得て持ち続ける。操る人に行くのは Debt だけである（POトークン、EM p.4）。廃棄した札は脇に置き、ターンの終わりに操られた人の捨て札に戻るが、廃棄したことは変わらない（Dominion-Alchemy-Rules p.5）。操る人が、操られた人の Bandit で自分の札を廃棄すると、操る人が得る。
- 廃棄でないもの: 捨てること、場から山へ戻ること（Reckless）、マットや脇に置くこと、獲得では得ない。
- Trait と Way: Reckless の札が指示を2回たどって2枚廃棄すれば、2つ得る。Way を選んだ札は自分の指示の廃棄をせず、脇の札（Chapel など）が廃棄すればその分を得る。
- トークンの数は、両方のプレイヤーの分が両方に見える。

受け入れるどの札の廃棄でも Tomb は働く。札を使う札（Band of Misfits、Throne Room など）や Inheritance の Estate が廃棄する札を使う時も、同じ手順を通る。

### Tower（Landmark、EM p.14）

- 終了時、空の Supply の山から来た、勝利点カードでない持っている札 1 枚につき 1 点。Curse は数える。
- 分割された山は全部なくなって初めて空である（EM p.14）。

### Triumphal Arch（Landmark、EM p.14）

- 終了時、持っている Action の札を名前ごとに数え、2番目に多い名前の枚数 1 枚につき 3 点。1 位が並べばその片方の枚数が 2番目である（EM p.14）。Action の名前が1種なら 0 点である（読み）。

### Wall（Landmark、EM p.14）

- 終了時、持っている札の 16 枚目から、1 枚につき 1 点失う（EM p.14）。

### Wolf Den（Landmark、EM p.14）

- 終了時、ちょうど 1 枚だけ持つ札の名前ごとに 3 点失う（EM p.14）。

## エンジンのテスト

Overlord と Debt は `engine/src/cards/empires/overlord.rs` にある。

| 規則 | テスト |
|---|---|
| 選べる山（5 コインの Action は選べる、Duration、Command、Potion のコスト、空の山、Overlord 自身は選べない。Stop はない） | `the_choice_offers_the_piles_the_rule_allows_and_nothing_else` |
| Debt か Potion のあるコスト、Command と Duration の種別（受け入れる札にない形を作ったコストで） | `debt_and_potion_costs_are_never_cheap_enough` |
| 置いたまま使う。2つの使用を1回ずつ数える | `overlord_on_a_supply_village_plays_it_in_place` |
| 使い直すたびに選び直す（Throne Room、Royal Carriage） | `throne_room_on_overlord_asks_for_each_play`、`royal_carriage_on_overlord_asks_again` |
| 選んだ札の自分を動かす指示は失敗する（Supply の Royal Carriage は酒場マットへ行かない） | `the_inner_card_s_move_of_itself_fails` |
| Band of Misfits と同じ答えで同じ結果（play-in-place の P7） | `band_of_misfits_and_overlord_play_a_workshop_alike` |
| 選べる山がない時は何も尋ねず、Debt も返さない | `with_no_pile_allowed_overlord_asks_nothing_even_in_debt` |
| 選んだ山と Debt は公開、選んだ札が隠すものは隠れたまま | `the_pile_chosen_and_the_debt_are_shown_to_the_other_player`、`the_cards_a_supply_smithy_draws_are_hidden_from_the_other_player` |
| Debt のコストを買うと Debt を受け取り、コインは減らない | `buying_a_debt_cost_gives_its_tokens` |
| Debt があると何も買えない | `no_card_is_bought_while_in_debt` |
| Debt を持ったままターンを終えられる | `a_turn_ends_with_debt` |
| フェイズの決定で返す（Action、財宝、購入。Night の決定は受け入れる札では起きない） | `debt_is_paid_at_each_phase_decision` |
| カードの決定で返す | `debt_is_paid_at_a_card_s_decision` |
| 相手のターンには返せない | `the_other_player_does_not_pay_in_my_turn` |
| Possession のターン | `in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt`、`in_a_possessed_turn_the_possessed_player_buys_again_after_buying_debt`（読み） |

Tomb は `engine/src/cards/empires/tomb.rs` にある。

| 規則 | テスト |
|---|---|
| 一度に廃棄した4枚で4つ、終了の得点に入る | `chapel_gives_a_token_for_each_of_four_cards` |
| 全部が動いた後に1枚ごとに働き、断れない | `every_card_moves_first_then_each_has_its_own_window` |
| Moneylender、Mine、Remodel は1枚で1つ。断れば 0 | `one_card_trashed_is_one_token` |
| Sentry は廃棄した枚数だけ。捨てた札では得ない | `sentry_gives_a_token_for_each_card_it_trashes` |
| ターンの始めに呼んだ Ratcatcher | `a_called_ratcatcher_s_trash_gives_a_token` |
| 相手の Bandit では、廃棄した人が得る | `the_victim_of_a_bandit_takes_the_token` |
| Supply からの廃棄（廃棄の手順だけを動かす） | `a_card_trashed_from_the_supply_gives_its_trasher_a_token` |
| Possession のターン | `a_possessed_player_takes_and_keeps_the_tokens_of_cards_that_come_back`、`the_possessor_takes_the_token_of_their_own_card` |
| Reckless の2回と、山へ戻ること | `a_reckless_card_trashes_twice_and_its_return_is_no_trash` |
| Way の脇の札の廃棄 | `the_way_s_chapel_gives_the_tokens_of_its_cards` |
| トークンは公開。Tomb がなければ得ない | `the_tokens_are_public_and_only_tomb_gives_them` |

得点だけの Landmark は、札ごとのファイル（`engine/src/cards/empires/`）にある。

| 規則 | テスト |
|---|---|
| 持ち札はどこにあっても数える（手札、山札、捨て札、場、マット、脇） | `every_zone_counts`、`a_card_that_waits_under_possession_counts` |
| 得点は 0 より下になり、高い方が勝ち、同点はターンの少ない方が勝つ | `the_result_holds_negative_scores_and_the_tie_rule` |
| Keep の同数は両者が得る。持たない Treasure は数えない | `five_points_for_each_treasure_a_player_has_most_of` |
| Triumphal Arch の 1 位の同数と、種別が2つの札 | `three_points_for_each_copy_of_the_second_action`、`cards_with_two_types_are_actions` |
| Tower は空の Supply の山の札だけ。勝利点の山と Heirloom は数えない | `a_point_for_each_card_of_an_empty_pile`、`victory_piles_never_count`、`an_heirloom_has_no_supply_pile` |
| Obelisk の山は Action の山から無作為に選び、全員に見える | `an_action_pile_is_chosen_at_random_and_is_public`、`without_an_action_pile_nothing_is_chosen` |
| Inheritance の Estate は Action に数えず、脇の札は数える | `under_inheritance_the_estates_are_no_actions_and_the_card_set_aside_counts` |
