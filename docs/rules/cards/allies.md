# Allies のカード（2人戦）

Allies の札のうち、2人戦の対局に入るもの全部を、私たちの言葉で短く書く。Ally 23 種、分割されない王国の山 25 種、分割された山 6 つの 24 種である。カードの文面は写さない。コストと種別は `data/cards/allies/` による。エンジンはこの拡張の札をまだ1つも持たない。この文書は実装の拠り所である。

## 出典

- 「Allies-2023 p.N」は手元の `sources/rulebooks/Allies~Rulebook~English~2023.pdf`（文字起こしは `sources/rulebooks/text/` の同名の `.txt`）の N ページ目で、印刷のページ番号と同じである。コインの記号の中の数は、札の画像から読んだ。
- ルールブックより後の変更は、手元の日本語のドミニオン wiki の次のページに従う。どのページもリポジトリには入れない。
  - 追加ターンに関する 2023 年のエラッタ（2025-03-04 の版。以下「追加ターンのページ」）: Voyage、Island Folk
  - 2025 年 2 月のエラッタ（2026-01-24 の版。以下「2025 年のページ」）: 場を離れた Duration、置いたまま使う札
  - 2026 年 4 月のエラッタ（2026-05-06 の版。以下「2026 年のページ」）: Royal Galley
  - 特性のページと無謀なのページ: 分割された山と Trait
- 「読み」は、出典に直接は書かれず、出典から推した解釈である。

## 共通の決まり

### Liaison と Ally の準備

- Liaison の種別を持つ札が王国に1枚でもあれば、Ally を1枚だけ無作為に使う。Liaison が何種類あっても1枚である。Ally は Event などの横長の札とは別の束で、ほかの横長の札の枚数を減らさない（Allies-2023 p.2、p.3）。
- Liaison は Bauble、Broker、Contract、Emissary、Guildmaster、Importer、Sycophant、Underling、Student である。Student は Wizards の山の札なので、Wizards を使う対局にも Ally が入る（読み）。
- Way of the Mouse の脇の札が Liaison（Underling、Sycophant、Student）の時も、同じく Ally を1枚使い、Favor を持って始めると読む。脇の札の準備も行うためである（[menagerie.md](menagerie.md) の Way of the Mouse）。
- 各プレイヤーは Favor を 1 持って始める。Importer の山がある対局では 5 持って始める（p.2、p.5）。
- Liaison が王国にも Way of the Mouse の脇にもない対局には、Ally も Favor もない。

### Favor

- Favor はプレイヤーが持つ数である。Coffers や Villager とは別に数える（p.3）。上限はない（読み。箱のトークンの枚数は遊びの制限にしない）。枚数は両方のプレイヤーに見える（読み: 各自のマットに置く）。
- 使えるのは最初のターンからである。ゲームが始まる前の準備では使えない（p.3）。
- 使うことはいつも任意である。Ally の能力が1回働くごとに使えるのは1回分で、「何度でも」と書く Ally だけが繰り返せる（p.3）。
- Favor を得る札の「+N Favor」は、数を足すだけである。上の準備により、Liaison の指示を解決する対局には必ず Ally がある。
- ゲームの終わりの残りの Favor は得点にならない。例外は Plateau Shepherds だけである（p.11）。

### Ally が働く時

Ally の能力は、同じ時に働くほかの能力と同じ窓に並び、持ち主が順を選ぶ（[turn-structure.md](../turn-structure.md) の窓の決まり）。どちらのプレイヤーにも同じ1枚が働く。

| 時 | Ally |
|---|---|
| 持ち主のターンの始め | Cave Dwellers、Crafters' Guild、Desert Guides、Forest Dwellers、Gang of Pickpockets、Mountain Folk |
| 持ち主の Buy フェイズの始め | Family of Inventors、League of Bankers、Market Towns、Peaceful Cult、Woodworkers' Guild |
| 札を獲得した時 | Architects' Guild、Band of Nomads、City-state、Trappers' Lodge |
| 札の使用を解決し終えた後 | Circle of Witches（Liaison）、Fellowship of Scribes（Action）、League of Shopkeepers（Liaison） |
| 山札を混ぜる時 | Order of Astrologers、Order of Masons |
| Clean-up で手札を捨てる時 | Coastal Haven |
| ターンの終わり | Island Folk |
| 得点を数える時 | Plateau Shepherds |

- Buy フェイズに入り直した時（Villa など）は、始めの能力がもう一度働く（読み）。
- ターンの始めの能力は、持続の効果（Caravan など）と同じ窓に並ぶ。順で結果が変わる（例: 引いた後に手札を替えるか、替えた後に引くか）。窓の途中で得た Favor は、まだ解決していない能力に使える（読み）。
- 「使用を解決し終えた後」は、使った札が Treasure の Liaison（Bauble、Contract）でも働く。使い直し（Throne Room、Royal Carriage など）は1回ごとに数える。Way を指示の代わりに使った Liaison と、置いたまま使った Liaison も数える（読み。Q-0215）。

### 分割された山と回転

- 山は6つで、それぞれ4種が4枚ずつの 16 枚である。安い札が上に来る順で始まる（p.3、p.6）。2人戦でも枚数は変わらない。Victory の種別を持つ札（Territory、Distant Shore、Stronghold）も 4 枚である。

| 山 | 上から下（コスト） |
|---|---|
| Augurs | Herb Gatherer（3）、Acolyte（4）、Sorceress（5）、Sibyl（6） |
| Clashes | Battle Plan（3）、Archer（4）、Warlord（5）、Territory（6） |
| Forts | Tent（3）、Garrison（4）、Hill Fort（5）、Stronghold（6） |
| Odysseys | Old Map（3）、Voyage（4）、Sunken Treasure（5）、Distant Shore（6） |
| Townsfolk | Town Crier（2）、Blacksmith（3）、Miller（4）、Elder（5） |
| Wizards | Student（3）、Conjurer（4）、Sorcerer（5）、Lich（6） |

- 買えて獲得できるのは、一番上の札だけである。山の中身と順は、いつでも誰でも順を変えずに見られる（p.3）。
- 回転: 一番上の札と、その直下に続く同じ名前の札の全部を、順のまま山の下へ移す（p.3）。離れた所にある同じ名前の札は動かない。山の札が1種類だけなら、何も変わらない。空の山を回転しても何も起きない。
- 回転できる札は、各山のいちばん安い札と Battle Plan である。Herb Gatherer は Augurs、Tent は Forts、Old Map は Odysseys、Town Crier は Townsfolk、Student は Wizards を回転できる。Battle Plan はどの Supply の山でも回転できる（p.3、p.6）。どれも任意である。
- 札が山に戻ると（Swap、無謀な札など）、一番上に載る（[empires.md](empires.md) の分割された山と同じ。無謀なのページ）。そのため順は崩れ、同じ名前が離れた2か所に分かれることがある（p.3）。
- コストで獲得先を選ぶ効果は、今の一番上の札だけを、その札のコストと種別で見る。「Augur を獲得する」効果は、その時の一番上の札を得る（p.6）。
- 山は、16 枚の全部がなくなった時にだけ空である。終了条件（3つの山が空）と、空の山を数える札（Carpenter、Territory）は、この意味で数える（読み: [empires.md](empires.md) の分割された山と同じ）。
- 山そのものの種別を聞く効果は、ランダマイザーの札に従う（p.3）。6つの山は Action の山で、Victory の山ではない（p.10、特性のページ）。ランダマイザーのコストは、いちばん安い札のコストと読む（Q-0217）。
- 山を指定する効果（山の上のトークン、Trait、Young Witch の bane）は、その山の札の全部に働く（p.3、特性のページ）。

### Duration

Duration の決まりは [seaside.md](seaside.md) の共通の決まりに従う（p.3）。この拡張の Duration は Contract、Conjurer、Garrison、Highwayman、Importer、Royal Galley、Stronghold、Voyage、Warlord である。場を離れた Duration は、残していた効果を失う（2025 年のページ）。

### すでに動く札との関係

- Attack は Archer、Barbarian、Highwayman、Skirmisher、Sorcerer、Sorceress、Warlord である。Moat はこれらの使用に応答できる。Circle of Witches と Gang of Pickpockets は Attack の使用でないので、Moat は働かない（p.9、p.10）。
- Throne Room と Royal Carriage は指示をもう一度たどる。選ぶ部分は毎回選ぶ。Royal Carriage は場に残った Action にだけ呼べる。Treasure（Bauble、Contract、Sunken Treasure）は Throne Room の対象でない。
- Band of Misfits と Inheritance（4 コイン以下）、Overlord（5 コイン以下）は、Command でも Duration でもない Action を、Supply の山の一番上から選ぶ（2025 年のページ、[dark_ages.md](dark_ages.md)、[empires.md](empires.md)）。Way of the Mouse の脇の札は、使っていない 2 か 3 コインの Duration でない Action である（[menagerie.md](menagerie.md)）。分割された山の札は、次の行に含める。

| 置いたまま使う手段 | 使えるこの拡張の札 |
|---|---|
| Way of the Mouse | Town Crier、Sycophant、Underling、Sentinel、Merchant Camp、Herb Gatherer、Battle Plan、Tent、Old Map、Blacksmith、Student |
| Band of Misfits、Inheritance | 上の行の全部と、Town、Courier、Broker、Innkeeper、Carpenter、Acolyte、Archer、Miller |
| Overlord | 上の2行の全部と、Barbarian、Capital City、Emissary、Galleria、Guildmaster、Hunter、Modify、Skirmisher、Specialist、Swap、Sorceress、Sorcerer、Hill Fort、Elder |

- 置いたまま使った札は場にない。「これ」を動かす指示（Acolyte の廃棄、Student の山札へ）は失敗する（[play-in-place.md](../../design/play-in-place.md)）。
- Outpost: Voyage と Island Folk の追加ターンにも Outpost と同じ制限があり、通常のターンも数えて、同じ人の3回続けてのターンにはならない（追加ターンのページ、[turn-structure.md](../turn-structure.md) の手順 1.2）。追加ターンを2回続けて行えないのは Possession のターンだけの制限である。順の扱いは [alchemy.md](alchemy.md) の Possession と Q-0011、Q-0123。
- Possession: ターンは操られた人のもので、決定は操る人がする。Favor は操られた人のもののままで、使うかは操る人が決める。操られた人の札が与える Favor も操られた人に入る（読み。操る人へ回るのは札と Debt である。[empires.md](empires.md)）。札は操る人が獲得するので、獲得した時の能力（Sycophant の Favor、Territory の Gold、獲得した時の Ally）は操る人に働き、操る人の Favor を使う（読み。Q-0219）。例外は City-state で、自分のターンにしか働かない（p.9）。操る人のターンではないので、操る人に回った Action の獲得には使えない。操られた人は何も獲得していないので、こちらにも働かない。同じ理由で、操られた人が使った Garrison と Skirmisher の「獲得するたびに」も起きないと読む（Q-0104 の廃棄のトークンと同じ形）。
- Trait: 分割された山に付いた Trait は、その山の4種の全部に働く（特性のページ）。

### 見えるもの

- 両方に見える: 使う Ally、各自の Favor の数、分割された山の中身と順、Contract が脇に置いた札、Royal Galley で残る札、Garrison の上のトークン、Family of Inventors の山の上の Favor、公開した札、獲得した札、廃棄した札。
- 持ち主だけに見える: Coastal Haven で手に残す札、Order of Astrologers と Order of Masons が見る札、Sentinel と Forest Dwellers と Miller が見る札、Herb Gatherer と Courier が見る捨て札の中身。
- 何枚かを一度に捨てる時、相手に見えるのは枚数と、一番上の1枚である（Q-0009）。

## Ally

### Architects' Guild（Ally、Allies-2023 p.9）

- 札を獲得した時、Favor を 2 使ってよい。そうした場合、その札より安い、Victory の種別を持たない札を1枚獲得する。
- 1回の獲得につき1回だけである。この能力で得た札の獲得でもまた働くので、Favor があれば鎖のように続けられる（p.9）。
- 「安い」は獲得した時のコストで比べる（Debt と Potion の比べ方は [empires.md](empires.md)、Q-0008）。該当する札がなければ何も得ない。
- 操作の順: 使うかを決め、札を選ぶ。どのターンの獲得でも働く（読み）。

### Band of Nomads（Ally、Allies-2023 p.9）

- コスト 3 以上の札を獲得した時、Favor を 1 使ってよい。+1 Card、+1 Action、+1 Buy のどれか1つを得る。
- コストは獲得した時の値で見る（p.9）。Debt と Potion の部分は「3 以上」に数えない（読み）。
- 1回の獲得につき1回だけである。自分のターンでない獲得でも働き、その時は +1 Card だけに意味がある（読み）。

### Cave Dwellers（Ally、Allies-2023 p.9）

- ターンの始めに Favor を 1 使ってよい。そうした場合、手札を1枚捨て、次に1枚引く。Favor がある限り何度でも繰り返せる。
- 捨てる札がなくても引く（p.9）。引く時は必要ならシャッフルする。

### Circle of Witches（Ally、Allies-2023 p.9）

- Liaison の使用を解決し終えた後、Favor を 3 使ってよい。相手は Curse を1枚獲得する。
- その Liaison で得た Favor も使える。Attack の使用でないので Moat は働かない（p.9）。
- 使用1回につき1回である。Curse の山が空なら何も起きないが、Favor は使う（読み）。

### City-state（Ally、Allies-2023 p.9）

- 自分のターンに Action の札を獲得した時、Favor を 2 使ってよい。そうした場合、その札を使う。Action の権利を使わない。
- 獲得した札が獲得した場所にまだある時だけ使える。捨て札で上に別の札が載っても使える（p.9）。
- Buy フェイズに使っても、その札の +Action で Action の札を足して使うことはできない。引いた Treasure を使えるのは、このターンにまだ何も買っていない時だけである（p.9）。
- 自分のターンだけで働く（p.9）。Possession のターンは操られた人のターンなので、獲得が回った操る人は使えない（「すでに動く札との関係」）。同じ獲得で Trappers' Lodge のように札を動かす能力が先に解決すると、使えなくなる。

### Coastal Haven（Ally、Allies-2023 p.9）

- Clean-up で手札を捨てる時、Favor を好きな数だけ使ってよい。使った数の手札の札を、捨てずに次のターンへ残す。
- 次の手札はいつもの枚数（ふつう 5 枚、Outpost なら 3 枚）を引き、残した札はその外に足す（p.9）。
- 残す札を選ぶのは持ち主で、相手には枚数だけが分かる。手札より多く使うことはできないと読む。
- 時点は Clean-up の手札を捨てる所で、次の手札を引く前である（[turn-structure.md](../turn-structure.md)）。

### Crafters' Guild（Ally、Allies-2023 p.9）

- ターンの始めに Favor を 2 使ってよい。そうした場合、コスト 4 以下の札を1枚、山札の一番上に獲得する（p.9。4 は札の画像の数）。
- 条件に合う札がなければ何も得ない。

### Desert Guides（Ally、Allies-2023 p.10）

- ターンの始めに Favor を 1 使ってよい。そうした場合、手札を全部捨て、5 枚引く。引いた後でまた使ってよく、繰り返せる（p.10）。
- 手札が 0 枚でも引く。引く途中のシャッフルはふつうに行う。
- 何枚かを一度に捨てるので、相手には枚数と一番上の1枚が見える（Q-0009）。

### Family of Inventors（Ally、Allies-2023 p.10）

- Buy フェイズの始めに、持っている Favor を1つ、Victory の山でない Supply の山の上に置いてよい。置いた Favor は戻らない。
- その山の札は、山の上の Favor 1 つにつきコストが 1 下がる。0 未満にはならない。全部のプレイヤーに、いつでも、どこにある札にも働く（p.10）。
- 2 つ置けば 2 下がる（p.10）。
- 分割された山は、ランダマイザーが Victory でなければ置ける。Allies の6つの山は置ける。Castle の山は置けない（p.10）。
- Silver、Gold、Copper、Curse の山は Victory の山でないので置ける（読み）。
- Debt と Potion の部分は下がらない（読み）。

### Fellowship of Scribes（Ally、Allies-2023 p.10）

- Action の使用を解決し終えた後、手札が 4 枚以下なら、Favor を 1 使って +1 Card してよい。
- 手札の枚数は解決し終えた時点で数える。使用1回につき1回である（p.10）。

### Forest Dwellers（Ally、Allies-2023 p.10）

- ターンの始めに Favor を 1 使ってよい。そうした場合、山札の上の 3 枚を見て、好きな枚数を捨て、残りを好きな順で上に戻す。
- 1 ターンに1回である（p.10）。山札が足りなければ捨て札を混ぜ、それでも足りなければある分だけ見る。
- 捨てる札は、相手に枚数と一番上の1枚が見える。見た札と戻す順は持ち主だけが知る。

### Gang of Pickpockets（Ally、Allies-2023 p.10）

- 毎ターンの始めに、Favor を 1 使うか、手札が 4 枚になるまで捨てるかを選ぶ。使わない時の捨てる部分は必須である。
- 手札が 4 枚以下なら何も捨てない（p.10）。使ってもよい。
- Attack でないので Moat は働かない（p.10）。
- ほかのターンの始めの効果と順を選べる。引く効果を後にすると、引いた札を捨てずに済む。

### Island Folk（Ally、Allies-2023 p.10、追加ターンのページ）

- ターンの終わりに Favor を 5 使ってよい。そうした場合、このターンの後に自分の追加ターンを得る。
- この追加ターンは、同じ人の3回続けてのターン（通常のターンも数える）になる時は行わない（p.10、追加ターンのページ）。行わなくても Favor は戻らない。
- 同じ制限の付いた追加ターンが同じ人に2つ待っている時（Voyage と Island Folk など）、続けて行えるのは多くて1つである。どちらを行うかは、ターンを得る人が選ぶ（追加ターンのページ、[turn-structure.md](../turn-structure.md) の手順 1.2）。Voyage の方を選ぶとそのターンは手札から使える札が 3 枚までで、Island Folk の方なら制限はない。エンジンは今、予約された順に取るので、Voyage を加える時はこの選ぶ決定が要る。
- 制限のない追加ターン（Seize the Day など）も待っている時は、制限のある方を先に行えば両方行える。
- 追加ターンの扱いは [seaside.md](seaside.md) の Outpost と [alchemy.md](alchemy.md) の Possession に従う。

### League of Bankers（Ally、Allies-2023 p.10）

- Buy フェイズの始めに、持っている Favor 4 につき +1 コイン（端数切り捨て）。Favor は減らない。必須である。

### League of Shopkeepers（Ally、Allies-2023 p.10）

- Liaison の使用を解決し終えた後、持っている Favor が 5 以上なら +1 コイン。10 以上なら、さらに +1 Action と +1 Buy。Favor は使わない。必須である。
- どの Liaison でも働く。Favor をどの Liaison で得たかは関係しない（p.10）。

### Market Towns（Ally、Allies-2023 p.10）

- Buy フェイズの始めに、Favor を 1 使ってよい。そうした場合、手札の Action を1枚使う。何度でも繰り返せる。
- 1枚を解決し終えてから、次を使うかを決める（p.10）。
- 使う札の +Action は Buy フェイズの Action の使用に使えない（読み: City-state の解説と同じ）。引いた Treasure は、何も買っていないので使える。

### Mountain Folk（Ally、Allies-2023 p.10）

- ターンの始めに Favor を 5 使ってよい。+3 Cards。5 に満たない時は使えない（p.10）。

### Order of Astrologers（Ally、Allies-2023 p.11）

- 山札を混ぜる時、Favor を使ってよい。1 使うごとに、混ぜる札を1枚選んで上に置く。残りはいつもの通り混ぜる。
- 中身を見られるのは Favor を1つ以上使った時だけである。見た後で、さらに使ってよい（p.11）。
- 混ぜる前に残っている山札の札も見られる。例えば残り 2 枚を見てから、使うかと何を上に置くかを決める（p.11）。
- その混ぜを起こした札（Emissary、Underling）がまだ与えていない Favor は使えない（p.11）。
- 「上」は混ぜた束の上と読む。残っている山札の札はその上にある（Q-0214）。
- 混ぜるたびに働くので、引く途中の混ぜだけでなく、札の指示で混ぜる時にも働く（p.11）。
- 相手には、混ぜた事実と使った Favor の数が見える。

### Order of Masons（Ally、Allies-2023 p.11）

- 山札を混ぜる時、Favor を使ってよい。1 使うごとに、札を2枚まで選んで捨て札に置き、混ぜる束に入れない。
- 見られる条件と、後から足して使えることは Order of Astrologers と同じである（p.11）。
- 抜いた後の札が、引く（見る、公開するなど）枚数に足りなくても、その指示の途中で抜いた札を混ぜ直すことはせず、ある分だけ行うと読む（混ぜても足りない時はある分だけ行う一般の決まり。[turn-structure.md](../turn-structure.md) の D1。Q-0214）。抜いた札は捨て札に残り、次に山札が空で札が要る時に混ぜる。その時は Favor をまた使える。
- 全部の札を選べば、混ぜる札はなくなる。置いた捨て札は、相手に枚数と一番上の1枚が見える（読み: Q-0009 と同じ扱い）。

### Peaceful Cult（Ally、Allies-2023 p.11）

- Buy フェイズの始めに、Favor を好きな数だけ使い、同じ数の手札を廃棄してよい。
- 順は、Favor をまとめて払い、廃棄する札を全部選び、全部廃棄し、その後で廃棄した時の能力を好きな順で解決する（p.11）。
- 手札より多く使うことはできないと読む。

### Plateau Shepherds（Ally、Allies-2023 p.11）

- 得点を数える時、Favor 1 つと、持っているコスト 2 の札 1 枚を組にする。1 組が 2 点である。組の数は、Favor の数と該当する札の枚数の小さい方である（p.11）。
- コストは数える時の値で、山の上の Favor（Family of Inventors）や安価な Trait のようなゲーム中ずっと働く変化を含めて、ちょうど 2 の札を数える（読み）。Debt や Potion を持つコストは数えない（読み）。
- 持っている札は、山札、手札、捨て札、場、マットなどの全部である。

### Trappers' Lodge（Ally、Allies-2023 p.11）

- 札を獲得した時、Favor を 1 使ってよい。そうした場合、その札を山札の一番上に置く。
- 山札が空なら、その札が唯一の札になる（p.11）。捨て札は混ぜない。
- 札が獲得した場所（捨て札なら上に別の札が載っていてもよい）にまだある時だけ置ける。どのターンの獲得でも働く（読み）。

### Woodworkers' Guild（Ally、Allies-2023 p.11）

- Buy フェイズの始めに、Favor を 1 使って、手札の Action を1枚廃棄してよい。廃棄できた場合、Action を1枚獲得する。
- 獲得する Action のコストに制限はない。Debt や Potion を持つ札も選べる（p.11）。獲得は、できる札があれば必須である。
- 手札に Action がなければ、廃棄も獲得も起きない。

## 王国の札（分割されない山）

### Barbarian（コスト 5、Action・Attack、Allies-2023 p.4）

- +2 コイン。相手は山札の上の 1 枚を廃棄する。その札のコストが 3 以上なら、その札と種別を1つでも共有し、より安い札を1枚獲得する。3 未満なら Curse を獲得する。
- 3 以上で、共有する安い札がない時は、何も獲得しない。Curse も得ない（p.4）。
- 共有する種別はどれでもよい。分割された山の札は、Augur などの山の種別と Liaison も共有の相手になる（例: Contract を廃棄すると Duration、Treasure、Liaison のどれかの札）（p.4）。獲得する札を選ぶのは、獲得する人である。
- 相手は手番の順に解決する（p.4）。2人戦では相手1人である。
- 山札が空なら捨て札を混ぜる。それも空なら廃棄できず、Curse を得ると読む（Q-0212）。
- 廃棄した札は公開になる。廃棄した時の能力（Sycophant、Lich など）は持ち主に働く。

### Bauble（コスト 2、Treasure・Liaison、Allies-2023 p.4）

- 次の4つから違う2つを選ぶ: +1 Buy、+1 コイン、+1 Favor、このターン中に札を獲得した時、その札を山札の上に置いてよい（p.4）。
- 2つを選んでから、選んだものを札に書かれた順に行う（読み）。
- 最後の選択肢の置く行為は獲得ごとに任意である。同じ札が2回働いても、置けるのは1回だけ（札が動いた後は置けない）。
- 財宝の出力は選択肢で決まるもので、札の固定のコインはない。

### Broker（コスト 4、Action・Liaison、Allies-2023 p.4）

- 手札を1枚廃棄し、そのコスト 1 につき次のどれか1つを得る: +1 Card、+1 Action、+1 コイン、+1 Favor。
- 廃棄してから、廃棄した札のコストを見て選ぶ（読み）。コストの Debt と Potion の部分は数えない（p.4）。
- 手札がなければ何も廃棄せず、何も得ない。コスト 0 を廃棄した時も何も得ない。

### Capital City（コスト 5、Action、Allies-2023 p.4）

- +1 Card、+2 Actions。次に、手札を 2 枚捨てて +2 コインしてよい。次に、コインを 2 払って +2 Cards してよい。この順である（p.4）。
- 手札が 2 枚未満でも捨てることを選べる。捨てられる分を捨てるが、2 枚捨てた時だけコインを得る（p.4）。
- 払うコインは、ターン中にすでに持っている分である。この指示の中で Treasure を使うことはできない（p.4）。
- 2 枚捨てる時は一度に捨てる。

### Carpenter（コスト 4、Action、Allies-2023 p.4）

- 使った時に Supply に空の山がなければ、+1 Action と、コスト 4 以下の札1枚の獲得。
- 空の山が1つ以上あれば、手札を1枚廃棄し、廃棄した札のコストより 2 まで高い札を1枚獲得する。+1 Action はない（p.4）。
- 手札がなければ廃棄も獲得もしない。条件に合う札がなければ獲得しない。

### Contract（コスト 5、Treasure・Duration・Liaison、Allies-2023 p.4）

- +2 コイン、+1 Favor。手札の Action を1枚脇に置いてよい。次の自分のターンの始めに使う。
- 脇に置いたら、次のターンに必ず使う。脇の札は表向きである（p.4）。
- 脇に置かなければ、このターンの Clean-up で捨てる。置いた場合は、次のターンの Clean-up まで場に残る（p.4）。
- 脇の札の使用は Action の権利を使わない。使った札が Duration なら、その札は自分の決まりで場に残り、Contract は残らない（読み）。
- 場を離れた Contract の脇の札は使われないと読む（2025 年のページの決まり）。

### Courier（コスト 4、Action、Allies-2023 p.4）

- +1 コイン。山札の一番上の 1 枚を捨てる（必要ならシャッフルする）。次に捨て札を見て、Action か Treasure を1枚使ってよい（p.4）。
- 使う札は Action の権利を使わない。山札も捨て札も空なら何も起きない。
- 捨て札の中身を見るのは持ち主だけである。使った札は相手に見える。
- 捨て札から使った Duration は自分の決まりで場に残り、Courier は残らない（読み）。

### Emissary（コスト 5、Action・Liaison、Allies-2023 p.4）

- +3 Cards。引く中でシャッフルが起きた場合、+1 Action と +2 Favor（p.4）。
- シャッフルは、捨て札に1枚以上ある時だけ数える。捨て札が空の時の「混ぜ」は数えない（p.4）。
- 引き終えてから判定する。Favor はこの混ぜには使えない（p.11）。

### Galleria（コスト 5、Action、Allies-2023 p.4）

- +3 コイン。このターン中、コストが 3 か 4 の札を獲得するたびに +1 Buy。
- コストは獲得した時の値で見る（p.4）。Debt や Potion を持つコストは数えない（読み）。
- 使った後の獲得にだけ働く。使うたび（Throne Room の2回目を含む）に、別々に働く。

### Guildmaster（コスト 5、Action・Liaison、Allies-2023 p.5）

- +3 コイン。このターン中、札を獲得するたびに +1 Favor。
- 使うたびに別々に働く。獲得で Ally が働く時は、いま得た Favor を使える（順は持ち主が選ぶ）（p.5）。

### Highwayman（コスト 5、Action・Duration・Attack、Allies-2023 p.5）

- 使った時には何もしない。次の自分のターンの始めに、これを場から捨てて +3 Cards。それまで、相手が各ターンに最初に使う Treasure は何もしない。
- 捨てるのが先で、引く札の中にこれが来ることがある（p.5）。Throne Room で2回使うと、捨てるのは1回で、6 枚引く（p.5）。
- 相手の追加ターンも含めて、毎ターンに働く。複数の Highwayman があっても、1ターンに無効になる Treasure は1枚である（p.5）。
- 無効になる Treasure は、使用時の指示をしないだけで、場に出て使った扱いになる。Action でもある Treasure も同じである。線の下の能力は止まらない。Action でもある Treasure は Way や Enchantress を代わりに当てられ、どちらを適用するかは使った人が決める（p.5）。
- Treasure の Duration（Contract、Astrolabe）が無効になれば、次のターンの効果がなく、そのターンに捨てる。
- 使い直し（Specialist など）で同じ Treasure が2回使われる時、無効なのは1回目だけと読む（Q-0213）。
- Moat は、Highwayman の使用に応答する。

### Hunter（コスト 5、Action、Allies-2023 p.5）

- +1 Action。山札の上の 3 枚を公開する。そこから Action 1枚、Treasure 1枚、Victory 1枚を手札に入れ、残りを捨てる。
- この順に選び、該当する札があれば必ず取る。複数の種別を持つ札はどの枠にも使えるが、1枚は1回だけである（p.5）。
- 山札が足りなければ混ぜ、足りない分は公開できる分だけである。
- 捨てる札は公開済みである。
- 残りの札はエンジンが1枚ずつ捨てるので、一番上にはいつも、重ねていた順で一番深い札が来る。何枚かを一度に捨てる時に `Chance` が一番上を選ぶ扱い（Q-0009）との違いである。一度に捨てる動きを使うと、公開した札を相手が忘れるためである。

### Importer（コスト 3、Action・Duration・Liaison、Allies-2023 p.5）

- 使った時には何もしない。次の自分のターンの始めに、コスト 5 以下の札を1枚獲得する（必須）。
- 準備で各プレイヤーは Favor を 4 余分に受け取る（始まりは合わせて 5）。Importer はゲーム中に Favor を与えない（p.5）。

### Innkeeper（コスト 4、Action、Allies-2023 p.5）

- +1 Action。次のどれか1つ: +1 Card。+3 Cards の後に 3 枚捨てる。+5 Cards の後に 6 枚捨てる（p.5）。
- 選んでから引く。手札が足りなければ、ある分を捨てる。まとめて一度に捨てる。

### Marquis（コスト 6、Action、Allies-2023 p.5）

- +1 Buy。その時の手札の枚数と同じ数の札を引く。次に手札が 10 枚になるまで捨てる。
- 数えるのは、Marquis が手札を出た後の枚数である。全部引けなくても、10 枚まで捨てる（p.5）。
- 10 枚以下なら捨てない。

### Merchant Camp（コスト 3、Action、Allies-2023 p.5）

- +2 Actions、+1 コイン。これを場から捨てる時、山札の上に置いてよい（任意）。
- 複数あれば、何枚置くかを選べる（p.5）。
- 捨てる代わりの能力は線の下なので、Way で指示を置き換えても働く。

### Modify（コスト 5、Action、Allies-2023 p.5）

- 手札を1枚廃棄してから、次のどれか1つ: +1 Card と +1 Action。廃棄した札より 2 まで高い札を1枚獲得する（p.5）。
- 廃棄を先に終え、廃棄した時の能力を解決してから選ぶ（読み）。
- 手札がなければ廃棄できず、獲得の方は何も得ない。引く方は選べると読む。

### Royal Galley（コスト 4、Action・Duration、Allies-2023 p.5、2026 年のページ）

- +1 Card。手札の Duration でない Action を1枚使ってよい（Action の権利を使わない）。
- 使った場合、そのアクションは次の自分のターンまで Clean-up で捨てない。次の自分のターンの始めに、まだ場にあれば使い直す（2026 年のページ）。脇に置くのではない。
- この間、使われた札は場にあり、場の札を数える効果や場の札を対象にする効果（Way、廃棄など）から見える。
- 次の自分のターンの Clean-up で、両方を捨てる。
- 1回目の解決で札が場を離れたら、残す理由がないので、Royal Galley はこのターンに捨てる（p.5 が脇に置けない時にこのターンで捨てることからの読み。Q-0210）。
- Royal Galley が場を離れると、使い直しは起きない（2025 年のページ）。使い直しの Action の使用は権利を使わない。
- p.5 が書く、札を脇に置く手順は、今の規則ではない。

### Sentinel（コスト 3、Action、Allies-2023 p.6）

- 山札の上の 5 枚を見る。そのうち 2 枚まで廃棄してよい。残りを好きな順で上に戻す。
- 山札が足りなければ混ぜ、それでも足りなければある分を全部見る（p.6）。
- 見た札は持ち主だけが知る。廃棄した札は公開になる。廃棄した時の能力は、廃棄を全部終えてから解決する（読み）。

### Skirmisher（コスト 5、Action・Attack、Allies-2023 p.6）

- +1 Card、+1 Action、+1 コイン。このターン中、Attack の札を獲得するたびに、相手は手札が 3 枚になるまで捨てる（p.6）。
- Moat は使った時に公開して防ぐ。後の獲得の時には公開できない（p.6）。
- 3 枚以下の相手は何もしない。使うたびに別々の能力になるが、結果は1回と同じである。

### Specialist（コスト 5、Action、Allies-2023 p.6）

- 手札の Action か Treasure を1枚使ってよい。使った場合、解決し終えてから、もう一度使うか、その札の写しを1枚獲得するかを選ぶ（p.6）。
- もう一度使うことは、札が場を離れていてもできる（p.6）。
- 写しは Supply からだけ得る。山がない、または一番上がその名前でなければ、何も得ない。選ぶこと自体はできる（p.6）。
- 2 回使った札が Duration なら、Specialist も場に残る。写しを得た場合は残らない（読み: p.3）。

### Swap（コスト 5、Action、Allies-2023 p.6）

- +1 Card、+1 Action。手札の Action を1枚、その山へ戻してよい。戻した場合、戻した札と違う名前の、コスト 5 以下の Action を Supply から1枚、手札に獲得する。
- 戻すことは廃棄でないので、廃棄した時の能力は働かない。獲得はふつうの獲得で、獲得した時の能力が働く（p.6）。
- 山へ戻した札は一番上に載る。分割された山では順が崩れる。
- 戻す山がない札（Necropolis などの Shelter）は戻せず、何も起きないと読む。条件に合う札がなければ獲得しない。戻した札は戻らない。

### Sycophant（コスト 2、Action・Liaison、Allies-2023 p.6）

- +1 Action。手札を 3 枚捨てる。1 枚以上捨てたら +3 コイン（p.6）。手札が 1 枚か 2 枚ならそれを全部捨てる。0 枚ならコインはない。
- これを獲得した時と廃棄した時に +2 Favor。得た Favor はすぐ使える（p.6）。
- まとめて一度に捨てる。

### Town（コスト 4、Action、Allies-2023 p.6）

- 次のどれか1つ: +1 Card と +2 Actions。+1 Buy と +2 コイン（p.6）。

### Underling（コスト 3、Action・Liaison、Allies-2023 p.6）

- +1 Card、+1 Action、+1 Favor（p.6）。引く時のシャッフルには、この Favor は使えない（p.11）。

## 分割された山の札

回転と一番上の扱いは、上の「分割された山と回転」にある。

### Augurs

#### Herb Gatherer（コスト 3、Action・Augur、Allies-2023 p.7）

- +1 Buy。山札を全部、捨て札に置く。捨て札を見て、Treasure を1枚使ってよい。Augurs を回転してよい。
- 山札を移すことは捨てる行為ではないので、「捨てた時」の能力は働かない（p.7）。使うことと回転はどちらも任意である（p.7）。
- 捨て札の中身を見るのは持ち主だけである。移した後に相手に見える一番上の1枚は、Q-0009 の一括の捨てと同じ扱いと読む。
- 山札が空なら移す札はないが、捨て札からの使用と回転はできる。

#### Acolyte（コスト 4、Action・Augur、Allies-2023 p.6）

- 手札の Action か Victory を1枚廃棄して Gold を獲得してよい。次に、これを廃棄して Augur を獲得してよい。2つは別々で、両方、片方、どちらもしないを選べる（p.6）。
- Gold は実際に廃棄した時だけ、Augur は実際にこれを廃棄した時だけ獲得する（p.6）。
- 得る Augur はその時の一番上の札で、Acolyte のこともある（p.6）。Augurs が空なら何も得ない。
- これが場にない時（置いたまま使った時、Throne Room の2回目）は、これの廃棄はできない。手札の廃棄は毎回できる。

#### Sorceress（コスト 5、Action・Attack・Augur、Allies-2023 p.8）

- +1 Action。カードの名前を1つ言う。山札の一番上を公開して手札に入れる。言った名前なら、相手は Curse を獲得する。
- 名前が外れても札は手札に入る（p.8）。山札と捨て札が空なら何も公開せず、相手も Curse を得ないと読む（Q-0212）。
- 名前はどのカードの名前でも言える（読み）。言った名前と公開した札は両方に見える。

#### Sibyl（コスト 6、Action・Augur、Allies-2023 p.8）

- +4 Cards、+1 Action。手札の1枚を山札の上に、別の1枚を山札の下に置く。
- 引いた後の山札が空なら、先に置く方が一番上になる（p.8）。
- 手札が 2 枚未満なら、できる分だけする。置く札は相手には見えない。下に置くことはシャッフルではない。

### Clashes

#### Battle Plan（コスト 3、Action・Clash、Allies-2023 p.6）

- +1 Card、+1 Action。手札の Attack を1枚公開して +1 Card してよい。最後に、Supply の山を1つ回転してよい。
- この順である（p.6）。回転はどの山でもよいが、意味があるのは分割された山、Castle、Knights、Ruins などだけである（p.6）。Knights と Ruins は一番上だけが見える山で、回転で下の札が現れる。
- 公開した Attack は手札に残り、相手に見える。

#### Archer（コスト 4、Action・Attack・Clash、Allies-2023 p.6）

- +2 コイン。手札が 5 枚以上の相手は、1 枚を伏せて残し、ほかを公開する。使った人が公開した札から1枚を選び、相手はそれを捨てる。
- 複数の相手は手番の順に行う（p.6）。伏せた1枚を使った人は知らない。
- 手札が 4 枚以下の相手は何もしない。

#### Warlord（コスト 5、Action・Duration・Attack・Clash、Allies-2023 p.9）

- +1 Action。次の自分のターンの始めに +2 Cards。それまで、ほかのプレイヤーは、同じ名前の札が自分の場に 2 枚以上ある Action を、手札から使えない。
- Moat は使った時に公開して防ぐ。
- 手札からの使用だけを止める。脇の札の使用（Golem など）は止まらない（p.9）。Throne Room の使い直しも止まらない。場に1枚ある時は Throne Room で手札の同じ名前を使え、2回目の使い直しもできる（p.9）。場に2枚ある名前は Throne Room の対象にもできない。
- Treasure は Action でない限り止まらない（p.9）。Action の Treasure（Crown）も止まる（読み）。

#### Territory（コスト 6、Victory・Clash、Allies-2023 p.8）

- 持っている名前の違う Victory の札 1 種につき 1 点（p.8）。複数の Territory も、それぞれが同じ数を数える。
- これを獲得した時、Supply の空の山 1 つにつき Gold を1枚獲得する。この獲得で Clashes の山が空になれば、その山も数える（p.8）。
- Gold の山が足りなければ、ある分だけ得る。

### Forts

#### Tent（コスト 3、Action・Fort、Allies-2023 p.8）

- +2 コイン。Forts を回転してよい。これを場から捨てる時、山札の上に置いてよい。
- 複数あれば、何枚置くかを選べる（p.8）。

#### Garrison（コスト 4、Action・Duration・Fort、Allies-2023 p.7）

- +2 コイン。このターン中、札を獲得するたびに、これの上にトークンを1つ置く。次の自分のターンの始めに、全部を外して、1 つにつき 1 枚引く。
- トークンはこれが場にある時だけ持つ。場を離れるとなくなる（p.7）。
- Throne Room で使うと、2回分の働きがあり、3 枚獲得すると 6 個になる。外せるのは1回なので、引くのは 6 枚である（p.7）。
- このターンに何も獲得しなければすることがなく、このターンに捨てる（読み: p.3）。トークンの数は両方に見える。

#### Hill Fort（コスト 5、Action・Fort、Allies-2023 p.7）

- コスト 4 以下の札を1枚獲得する。次に、その札を手札に入れるか、+1 Card と +1 Action を選ぶ。
- 獲得を解決し終えてから選ぶ。獲得した場所（ふつうは捨て札）に札がまだあれば手札に入れられ、上に別の札が載っていてもよい。動いていれば失敗する（p.7）。
- 獲得できる札がなければ、手札に入れる方は何もしない。引く方は選べると読む。

#### Stronghold（コスト 6、Action・Victory・Duration・Fort、Allies-2023 p.8）

- 次のどちらか: +3 コイン。次の自分のターンの始めに +3 Cards。2 点。
- コインを選ぶと、このターンに捨てる。引く方を選ぶと次のターンの Clean-up まで場に残る。Elder で両方を選んでも残る（p.8）。
- Throne Room の2回は、それぞれで選ぶ。

### Odysseys

#### Old Map（コスト 3、Action・Odyssey、Allies-2023 p.8）

- +1 Card、+1 Action。手札を1枚捨てる。+1 Card。Odysseys を回転してよい。この順である（p.8）。
- 捨てる札がなくても引くと読む。

#### Voyage（コスト 4、Action・Duration・Odyssey、Allies-2023 p.8、追加ターンのページ）

- +1 Action。このターンの後に追加ターンを得る（同じ人の3回続けてのターンになる時は行わない）。そのターンに手札から使える札は 3 枚までである（追加ターンのページ）。
- 使う札の種別に制限はなく、Treasure も数える。3 枚目より後も、手札の外から使うこと（Golem の脇の札など）はできる（p.8）。
- Throne Room で手札の札を使うと、Throne Room とその札が各 1 枚で、使い直しは数えない（p.8）。
- 追加ターンが得られなければ、このターンに捨てる。得られれば、追加ターンの Clean-up まで場に残る（読み: [seaside.md](seaside.md) の Outpost と同じ）。
- 制限は追加ターンの間だけである。相手の手番の手札からの使用（反応）は、制限の対象外と読む。

#### Sunken Treasure（コスト 5、Treasure・Odyssey、Allies-2023 p.8）

- 自分の場に同じ名前の札がない Action を、Supply から1枚獲得する。コストの制限はない。該当する札があれば必須である。
- コインは出さない（札の角の数は 0）。該当がなければ何も得ない（p.8）。
- 場の札は、このターンに使った札だけでなく、前のターンから残る Duration も含む（読み）。

#### Distant Shore（コスト 6、Action・Victory・Odyssey、Allies-2023 p.7）

- +2 Cards、+1 Action。Estate を1枚獲得する（必須）。2 点。
- Estate の山が空でも、引く枚数と Action は得る（p.7）。

### Townsfolk

#### Town Crier（コスト 2、Action・Townsfolk、Allies-2023 p.8）

- 次のどれか1つ: +2 コイン。Silver を1枚獲得する。+1 Card と +1 Action。選んだ後、どれを選んでも、Townsfolk を回転してよい（p.8）。
- Silver の山が空なら何も得ないが、選ぶことはできる。

#### Blacksmith（コスト 3、Action・Townsfolk、Allies-2023 p.7）

- 次のどれか1つ: 手札が 6 枚になるまで引く。+2 Cards。+1 Card と +1 Action（p.7）。
- 手札がすでに 6 枚以上なら、最初の選択肢は何も引かない。

#### Miller（コスト 4、Action・Townsfolk、Allies-2023 p.8）

- +1 Action。山札の上の 4 枚を見て、1 枚を手札に入れ、残りを捨てる。
- 混ぜた後でも 4 枚に満たなければ、ある分を見る（p.8）。1 枚もなければ何もしない。
- 残りはまとめて捨てる。

#### Elder（コスト 5、Action・Townsfolk、Allies-2023 p.7）

- +2 コイン。手札の Action を1枚使ってよい。その札が能力の選択肢を与える時は、このターン中、違う選択肢をもう1つ選んでよい（任意）。
- 対象は、書かれた選択肢から選ぶ能力だけである。獲得する札の選択（Workshop）のような選択は増えない（p.7）。1つの選択につき、足せるのは1つである。
- 選んだものは札に書かれた順に行う。例: Blacksmith で1つ目と3つ目を選ぶと、6 枚まで引いた後に +1 Card と +1 Action（p.7）。
- 選択のない Action も使え、その場合はいつも通りに解決する（p.7）。
- 働くのは Elder が使った札の選択だけである。使った札が別の札を使う時、その札の選択は増えないと読む。
- この拡張で選択肢を持つ Action は Broker、Innkeeper、Modify、Town、Town Crier、Blacksmith、Hill Fort、Stronghold、Specialist である。エンジンが今動かす札では、Druid の Boon を選ぶことがこれに当たるかは確かめていない。

### Wizards

#### Student（コスト 3、Action・Wizard・Liaison、Allies-2023 p.8）

- +1 Action。Wizards を回転してよい。手札を1枚廃棄する（必須）。廃棄した札が Treasure なら、+1 Favor と、これを山札の上に置く（必須）。
- 手札がなければ廃棄も Treasure の扱いもない。
- これが山札の上に行くと、同じターンに引いて使い直せる。Treasure でなければ場に残り、Clean-up で捨てる（p.8）。
- これが場にない時（置いたまま使った時）は、Favor は得るが、山札に置く部分は失敗する。

#### Conjurer（コスト 4、Action・Duration・Wizard、Allies-2023 p.7）

- コスト 4 以下の札を1枚獲得する。次の自分のターンの始めに、これを手札に戻す。
- 使い続ける限り、毎ターン戻る（p.7）。場を離れていれば戻らない。
- Throne Room で使うと獲得は2回で、手札に戻るのは1回である（読み）。戻すのは捨てることでないので、場から捨てた時の能力は働かない。

#### Sorcerer（コスト 5、Action・Attack・Wizard、Allies-2023 p.8）

- +1 Card、+1 Action。相手はカードの名前を1つ言い、山札の一番上を公開する。名前が違えば Curse を獲得する。当たっても外れても、公開した札は山札の上に戻す（p.8）。
- 2 回使うと、2 回目は相手が札を知っている（p.8）。
- 公開する札がない時は、名前が当たらないので Curse と読む（Q-0212）。名前はどのカードの名前でも言える。

#### Lich（コスト 6、Action・Wizard、Allies-2023 p.7）

- +6 Cards、+2 Actions。次の自分のターンを1回飛ばす。
- 飛ばすターンには、ターンの始めの能力もフェイズもない。手番は次の人へ進む。追加ターンも飛ばせる（p.7）。
- 飛ばしたターンは、行ったのと同じように同点の判定の回数に数える（p.7）。
- Lich を2回使うと2回飛ばす（p.7）。3回続けてのターンを数える時に、飛ばしたターンを間のターンと数えるかは Q-0211。
- これを廃棄した時: 廃棄置き場のこれを自分の捨て札に移し（獲得ではないので、獲得の能力は働かない）、廃棄置き場から、これより安い札を1枚獲得する。獲得の方は、できる札があれば必須で、獲得の能力が働く（p.7）。
- 安い札がなければ何も得ない。これが廃棄置き場にない時（Possession の脇、ほかの効果が動かした後）は、移せないが、獲得は行うと読む（Q-0218）。
- 持続でないので、使った後の Lich は Clean-up で捨てる。
- Band of Misfits、Overlord、Inheritance、Way of the Mouse では使えない（コスト 6）。Way を指示の代わりに使うと、ターンは飛ばさない。
