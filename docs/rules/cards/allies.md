# Allies のカード（2人戦）

Allies の札のうち、2人戦の対局に入るもの全部を、私たちの言葉で短く書く。Ally 23 種、分割されない王国の山 25 種、分割された山 6 つの 24 種である。カードの文面は写さない。コストと種別は `data/cards/allies/` による（違いが1件あり、Student の項に書く）。エンジンはこの拡張の札をまだ1つも持たない。この文書は実装の拠り所である。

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
- 各プレイヤーは Favor を 1 持って始める。Importer の山がある対局では 5 持って始める（p.2、p.5）。
- Liaison がない対局には、Ally も Favor もない。

### Favor

- Favor はプレイヤーが持つ数である。Coffers や Villager とは別に数える（p.3）。上限はない（読み。箱のトークンの枚数は遊びの制限にしない）。枚数は両方のプレイヤーに見える（読み: 各自のマットに置く）。
- 使えるのは最初のターンからである。ゲームが始まる前の準備では使えない（p.3）。
- 使うことはいつも任意である。Ally の能力が1回働くごとに使えるのは1回分で、「何度でも」と書く Ally だけが繰り返せる（p.3）。
- Favor を得る札の「+N Favor」は、数を足すだけである。Ally がなくても数は増えるが、Liaison があれば Ally もあるので、そうした場面はない。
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
- Outpost: Voyage と Island Folk の追加ターンと合わせても、同じ人の追加ターンは続けて 2 回にならない（追加ターンのページ。順の扱いは [alchemy.md](alchemy.md) の Possession と Q-0011、Q-0123）。
- Possession: ターンは操られた人のもので、決定は操る人がする。Favor は操られた人のもののままで、使うかは操る人が決める。操られた人の札が与える Favor も操られた人に入る（読み。操る人へ回るのは札と Debt である。[empires.md](empires.md)）。札は操る人が獲得するので、獲得した時の能力（Sycophant の Favor、Territory の Gold、獲得した時の Ally）は操る人に働き、操る人の Favor を使う（読み。Q-0219）。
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
- 自分のターンだけで働く（p.9）。同じ獲得で Trappers' Lodge のように札を動かす能力が先に解決すると、使えなくなる。

### Coastal Haven（Ally、Allies-2023 p.9）

- Clean-up で手札を捨てる時、Favor を好きな数だけ使ってよい。使った数の手札の札を、捨てずに次のターンへ残す。
- 次の手札はいつもの枚数（ふつう 5 枚、Outpost なら 3 枚）を引き、残した札はその外に足す（p.9）。
- 残す札を選ぶのは持ち主で、相手には枚数だけが分かる。手札より多く使うことはできないと読む。
- 時点は Clean-up の手札を捨てる所で、次の手札を引く前である（[turn-structure.md](../turn-structure.md)）。

### Crafters' Guild（Ally、Allies-2023 p.9）

- ターンの始めに Favor を 2 使ってよい。そうした場合、コスト 4 以下の札を1枚、山札の一番上に獲得する（p.9）。
- 4 は札の画像の数で、画像では読みにくい。未確認（Q-0216）。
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
- 追加ターンは続けて 2 回にならない（p.10、追加ターンのページ）。すでに追加ターンが待っている時に使っても、2つのうち1つしか行えないと読む。Favor は戻らない。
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
- 相手には、混ぜた事実と使った Favor の数が見える。

### Order of Masons（Ally、Allies-2023 p.11）

- 山札を混ぜる時、Favor を使ってよい。1 使うごとに、札を2枚まで選んで捨て札に置き、混ぜる束に入れない。
- 見られる条件と、後から足して使えることは Order of Astrologers と同じである（p.11）。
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
