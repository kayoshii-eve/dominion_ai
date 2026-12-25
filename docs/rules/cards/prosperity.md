# Prosperity のカード（第2版、王国25種と Platinum、Colony）

Prosperity 第2版の王国カード 25 種と、基本カードの Platinum、Colony の裁定を書く。`data/cards/prosperity/` の 27 件はこの 27 種である。エンジンが動かすのは Worker's Village、Monument、Bank、Expand、Bishop、Rabble、City、Magnate、Vault、Anvil、Forge、King's Court、Watchtower、Collection、Hoard、Tiara、Quarry、Peddler、Charlatan、Grand Market の 20 枚で、ほかはここが実装の拠り所になる。

出典は `sources/rulebooks/text/Prosperity~Rulebook~English~2022.txt` と同じ PDF（以下 Prosperity-2022）で、p は PDF のページ番号である。カードの記号の中の数は 4 ページ目から 7 ページ目の画像で読んだ。一般の決まりの後の変更は、ユーザーが提供したか統括が取得した日本語のドミニオン wiki の次のページに従う。どのページもリポジトリには入れない。

- 2019 年の規則の変更のページ（移動阻止、コストの下限）
- 2025 年 2 月のエラッタのページ（場を離れた Duration、廃棄した札のコストの読み方）
- 2026 年 4 月のエラッタのページ（場の財宝の廃棄が及ぶ例）

2022 年のエラッタのページと 2024 年のエラッタのページに、Prosperity の札の項はない。2020 年版のページの Peddler と Quarry の書き直しは、Prosperity-2022 に入っている。カードの文面は写さず、私たちの言葉で書いた。出典で決まらない読みは「読み」か「仮定」と書き、[未決の質問](../open-questions.md) にしたものは ID を添える。コストは `data/cards/prosperity/` と一致する。

## 共通の決まり

### Platinum と Colony

- 使う時は必ず2種を一緒に使う。いつ使ってもよい。無作為に決める方法は、王国の札を1枚無作為に選び、それが Prosperity の札なら使う、というものである（Prosperity-2022 p.2）。dominion.games のレート戦での決め方は分からない（Q-0001）。
- どちらも Supply に置く基本カードで、王国の 10 山には数えない。2人戦の枚数は Platinum 12 枚、Colony 8 枚である（p.2）。
- ゲームの終わりの条件が1つ増える。各ターンの終わりに、Province の山が空、Supply の山が3つ以上空、Colony の山が空、のどれかならゲームが終わる（p.2）。Platinum と Colony の山も、空の山の数に入る Supply の山である。判定の時点と同点の扱いは変わらない（[turn-structure.md](../turn-structure.md)）。
- この2種を使う対局では、空の山を数える札（City など）も2つの山を数える。

### 勝利点トークン

- この版の Bishop、Collection、Investment、Monument が与える。使っていないトークンの置き場から取り、他のプレイヤーからは取らない。枚数に限りはない（Prosperity-2022 p.2）。
- 秘密ではない。誰でも全員の数を数えられる（p.2）。ゲームの終わりに点に足す。
- Possession のターンに操られた人が受け取る分は、操られた人のものになる（[empires.md](empires.md) の勝利点トークン）。

### 効果を持つ財宝

- 王国の財宝は Anvil、Bank、Collection、Crystal Ball、Hoard、Investment、Quarry、Tiara、War Chest の 9 種である（p.3）。基本の財宝と同じく Buy フェイズの財宝の段で使い、財宝を指す効果の対象になる。王国の山なので、基本の Supply の一部ではない。
- 手札の財宝は好きな順で使え、使わずに残してもよい。順は結果を変える（p.3）。
- 札か Event を買った後は、その Buy フェイズではもう財宝を使えない（p.3。Event は [turn-structure.md](../turn-structure.md) の手順 5）。Villa で Action フェイズに戻ってから入る次の Buy フェイズでは、また使える（[empires.md](empires.md)、EM p.11）。
- 「このターン」に続く効果（Collection、Hoard、Quarry、Tiara）は使用で登録し、札が場を離れても（Mint の廃棄など）ターンの終わりまで働く。使用の回数だけ重なる。
- Outpost の追加ターンと Possession のターンは別のターンである。前のターンの「このターン」の効果と War Chest の名指しは残らない。
- Throne Room と King's Court は Action の札だけを扱う。財宝を2回使うのは Tiara と Crown（[empires.md](empires.md)）などである。
- 「財宝を全部出す」（Q-0006）で自動に使ってよい候補は、決定がなく害もない Platinum、Collection、Hoard、Quarry と、Charlatan の対局の Curse である（読み）。Anvil、Crystal Ball、Investment、Tiara、War Chest は決定があるので含めない。Bank は先に出すとコインが減るので含めない。Collection を Anvil や War Chest より後に使うと、その獲得には働かない。Quarry を後に使うと、その獲得の上限には効かない。

### 買うことと獲得すること

- 買うとは、Buy フェイズに購入を1つ使い、コストを払って札を獲得することである。獲得は、買う以外の方法（Anvil、War Chest、Expand、Attack の Curse など）でも起きる。
- この版で買うことだけを見るのは2つである。Grand Market は買えない条件を持ち、Hoard は買って獲得した勝利点カードだけに働く。ほかの効果（Collection、Mint、Tiara、Watchtower）は獲得の方法を問わない。
- 獲得で働く効果は、札が行き先に着いた後に働く。1回の獲得で複数が働く時は、獲得した人が順を選ぶ。2人にまたがる時はターンの持ち主から行う（[menagerie.md](menagerie.md) の獲得した時と捨てた時の能力）。
- 獲得した札を動かす効果（Watchtower、Tiara）は、その札が獲得してから動いていない時だけ動かせる（移動阻止、2019 年の規則の変更のページ）。先の効果が動かしていれば失敗する。札を動かさない効果（Collection、Hoard、Mint の廃棄）は、札が動かされた後でも働く。
- Possession のターンに操られた人が買うか獲得するはずの札は、操る人が獲得する（[alchemy.md](alchemy.md) の Possession）。操られた人は何も獲得していないので、その人の Collection、Hoard、Tiara は働かない。操る人の Watchtower は自分の獲得に使える。

### 1枚を何度も使う

- King's Court は Action を3回、Tiara は財宝を2回使う。1回の使用を解決し切ってから次を使う。使うたびに指示の全部を行い、Attack の反応の窓と Way の選択も使用ごとに開く。
- 使い直す札は場に1枚である。場の札の枚数を数える効果（Bank、Peddler）には1枚と数える。
- Royal Carriage は、解決した後も場に残る Action の使用を使い直せる。Buy フェイズの Crystal Ball や、ターンの始めの Clerk で使った Action も同じである（[adventures.md](adventures.md)）。
- 1回目で札が場を離れても、後の使用は指示に従う。札自身を動かす指示だけが失敗する（[dark_ages.md](dark_ages.md)）。
- 一般の決まり（Throne Room を Throne Room で使う形、Duration と一緒に場に残る形）は [dominion.md](dominion.md) と [seaside.md](seaside.md) にある。

### ターン中に変わるコスト

- Quarry と Peddler はコストを下げる。下がるのはコインの部分だけで、0 未満にはならない。Potion と Debt は変わらない（[alchemy.md](alchemy.md) の +P を含むコストの比べ方）。
- 下げたコストは、どこにある札にも、どの目的にも効く。購入、獲得の上限、Expand と Forge と Bishop が読む廃棄した札のコスト、Command の札と Inheritance が選ぶ条件がそうである。
- コストは、効果がそれを読む時点の値である。廃棄した札は、廃棄置き場に移った後のコストを読む（2025 年 2 月のエラッタのページ）。
- Cheap などの他の増減と重なる。

### Attack

- この版の Attack は Charlatan、Clerk、Rabble で、Moat などの反応が働く。Bishop、Vault、War Chest は相手に選ばせるが Attack でない。

### 見えるもの

- 獲得、廃棄、公開した札は両方が知る。何枚かを一度に捨てた時に相手が見るのは枚数と一番上の1枚だけである（Q-0009）。
- 山札を見る効果（Crystal Ball）で見た札は、持ち主と、そのターンを操る人だけが知る。

## カード

### Anvil（コスト 3、Treasure、Prosperity-2022 p.4）

- +1 コイン。その後、手札の財宝を1枚捨ててもよい。捨てたら、コスト 4 以下の札を1枚、Supply から捨て札に獲得する（獲得は必須）。
- 捨てる札は1枚なので両方が見る。捨てた後で獲得する札がなければ、何も得ない。捨てる財宝がなければ、コインだけである。
- この獲得は購入ではない。コストはその時の値なので、Buy フェイズの Peddler は Action が2枚以上場にあれば候補になる。

### Bank（コスト 7、Treasure、Prosperity-2022 p.4、p.3）

- 使った時に場にある自分の財宝1枚につき +1 コイン。自分も数える。後から出した財宝は、得たコインを変えない。
- 2枚を続けて使うと、2枚目は1枚目より 1 多い。Tiara で2回使うと、使用ごとに数える。
- 前のターンから場にある Duration の財宝と、Action でもある財宝（Crown）も数える。

### Bishop（コスト 4、Action、Prosperity-2022 p.4）

- +1 コインと勝利点トークン1つ。手札を1枚廃棄し（手札があれば必須）、そのコストの 2 コインにつき（端数は切り捨て）勝利点トークン1つを得る。Potion と Debt は数えない。
- その後、他のプレイヤーは手札を1枚廃棄してもよい（任意）。相手は勝利点トークンを得ない。Attack でないので Moat は働かない。
- 手札がなくても +1 コインとトークン1つは得て、相手は廃棄できる。
- Throne Room と King's Court では、使用ごとに相手も廃棄できる。
- 例: Province を廃棄するとトークンは合わせて 5、Colony なら 6 である。

### Charlatan（コスト 5、Action・Attack、Prosperity-2022 p.4）

- +3 コイン。他のプレイヤーは Curse を1枚獲得する。Curse の山が空なら獲得はない。
- Charlatan を使う対局では、Curse はゲームを通じて、どこにあっても Curse であり財宝でもある。Charlatan を誰も持たず、誰も使っていなくても同じである。
- 財宝の段で使うと +1 コイン。終了時は −1 点のままである。「財宝を全部出す」での扱いは、上の「効果を持つ財宝」にある。
- 財宝としての扱いは次に及ぶ。
  - Mint は場の Curse を廃棄し、手札の Curse を公開して Curse を獲得できる。
  - Magnate と Bank と Investment は数える（Investment では「Curse」という1つの名前）。
  - Anvil で捨てられる。Crystal Ball で使える。Tiara で2回使える。
  - Rabble は公開した Curse を捨てさせる。Courtier で公開すると、種別が2つなので2つ選べる（p.4）。
  - Mine は Curse を廃棄でき、ほかの財宝を廃棄して Curse を手札に獲得することもできる。Bandit は銅貨でない財宝として廃棄できる。
  - Pooka は Curse を廃棄して 4 枚引ける（[nocturne.md](nocturne.md) の Pooka、日本語のドミニオン wiki の「プーカ」のページ）。
  - The Earth's Gift は手札の Curse を捨てて獲得に換えられる（[nocturne.md](nocturne.md)）。
  - Locusts が Curse より高い財宝を廃棄した時は、種類が共通でより安い札として Curse を選んで獲得できる（[nocturne.md](nocturne.md)）。
  - Transmute が Curse を廃棄すると、財宝なので Transmute を獲得する。Herbalist は場の Curse を山札の上に置ける（[alchemy.md](alchemy.md)）。
- Curse を使うことは財宝の使用で、Action の使用でないので、Way は使えない。

### City（コスト 5、Action、Prosperity-2022 p.4）

- +1 Card、+2 Actions。空の Supply の山が1つ以上あれば、さらに +1 Card。2つ以上あれば、加えて +1 Buy と +1 コイン。3つ以上でも増えない。
- 使った時に数え、後で山が空になったり戻ったりしても、得たものは変わらない。使い直すたびに数え直す。
- 数えるのは Supply の山だけで、Spoils などの Supply の外の山は数えない。

### Clerk（コスト 4、Action・Reaction・Attack、Prosperity-2022 p.4）

- +2 コイン。相手は、手札が 5 枚以上なら、そのうち1枚を選んで山札の上へ移す（必須）。
- 置いた札は公開しない。相手には枚数だけが分かる。山札が空なら、その札が山札の唯一の札になる（シャッフルしない）。
- 自分のターンの始めに、手札の Clerk を使ってもよい。何枚でも1枚ずつ使え、Action の残り回数を使わない。
  - これは Action の使用である。Attack の反応の窓が開き、Way を選べ、Royal Carriage で使い直せる。札は場に出て、そのターンの Clean-up で捨てる。
  - ほかのターンの始めの効果（Caravan の引きなど）と順を選べる。その引きで手に来た Clerk も使える（読み、Q-0171）。
  - Band of Misfits、Overlord、Inheritance の Estate は、ターンの始めに Clerk として使えない。場に出さずに使う札では、区切り線の下の能力は働かない（[menagerie.md](menagerie.md)）。

### Collection（コスト 5、Treasure、Prosperity-2022 p.4）

- +2 コイン、+1 Buy。このターン、Action の札を獲得するたびに勝利点トークン1つを得る。
- 方法を問わない。複数枚と使い直しは重なる（2枚なら1回の獲得で 2 つ）。
- 使う前の獲得には働かない。種別は獲得した時のもので見る。Inheritance を買ったプレイヤーのターンには Estate も Action なので、その獲得でもトークンを得る（[adventures.md](adventures.md) の Inheritance）。獲得した札を Watchtower で廃棄しても得る。

### Colony（コスト 11、Victory、Prosperity-2022 p.2）

- 10 点。2人戦の山は 8 枚。山が空になったターンの終わりにゲームが終わる（上の Platinum と Colony）。

### Crystal Ball（コスト 5、Treasure、Prosperity-2022 p.4、p.3）

- +1 コイン。山札の上の1枚を見る（山札が空なら捨て札をシャッフルする。どちらも空なら何もない）。次のどれか1つをしてもよい: 廃棄する、捨てる、Action か財宝なら使う（自分が Inheritance を買っていれば Estate は Action である）。どれもしなければ山札の上に残る。
- 見た札は持ち主（と操る人）だけが知る。廃棄、捨てる、使うことは両方が見る。
- 使った札は場に出る。Action の残り回数は使わない。
- Buy フェイズに Action を使って +Actions を得ても、Action をさらに使えるようにはならない。引いた財宝は、まだ札を買っていないので使える。
- Buy フェイズの Action の使用でも、Way と反応の窓は働く。買っていないので購入には数えない。
- 使った札が Duration でも、Crystal Ball は1回しか使っていないので、そのターンの Clean-up で捨てる（読み。[seaside.md](seaside.md) の場に残る期間の決まりからの当てはめ）。

### Expand（コスト 7、Action、Prosperity-2022 p.5）

- 手札を1枚廃棄し（手札があれば必須）、コストが「廃棄した札のコスト + 3 コイン」以下の札を1枚獲得する（必須）。
- 手札がなければ何も獲得しない。ちょうど 3 高くなくてよく、安い札や、廃棄した札と同じ名前の札でもよい。
- Potion と Debt は廃棄した札の分まで入る（[alchemy.md](alchemy.md)）。合う札が Supply になければ、廃棄だけが起きる。
- 例: Gold を廃棄して Platinum、Province を廃棄して Colony を獲得できる。

### Forge（コスト 7、Action、Prosperity-2022 p.5）

- 手札から好きな数（0 枚でもよい）を一度に廃棄し、コストのコインの合計とちょうど同じコストの札を1枚獲得する。合うコストの札があれば獲得は必須で、なければ何も得ない。廃棄は残る。
- Potion と Debt は合計に足さない。Potion か Debt をコストに持つ札は獲得できない。
- 何も廃棄しなければ、コスト 0 の札（Copper、Curse など）を獲得する。
- コストは獲得の時点の値で足す。
- 廃棄の時に働く能力が複数あれば、順を選べる。

### Grand Market（コスト 6、Action、Prosperity-2022 p.5）

- +1 Card、+1 Action、+1 Buy、+2 コイン。
- 場に Copper が1枚でもあると、買えない。手札の Copper と、場を離れた Copper（Mint の廃棄など）は妨げない。ほかの財宝は、1 コインのものでも妨げない。
- 禁じるのは購入だけで、Expand などでの獲得はできる。
- 購入の合法手がこの条件で変わる。財宝を使う順と数の選択に関わる。

### Hoard（コスト 6、Treasure、Prosperity-2022 p.5）

- +2 コイン。このターン、勝利点カードを獲得した時、それが買った札なら、Gold を1枚獲得する。
- War Chest などで獲得した勝利点カードには働かない。勝利点の種別を含む札はどれも対象である。
- 使用ごとに重なる。Hoard 2 枚で Estate を2回買えば Gold は 4 枚である。
- Gold は Supply から捨て札に獲得する。Gold の山が空なら何もない。
- 買った札を Watchtower で廃棄しても Gold は得る。

### Investment（コスト 4、Treasure、Prosperity-2022 p.5）

- 手札を1枚廃棄する（手札があれば必須。なくても次へ進む）。その後、次の1つを選ぶ。
  - +1 コイン。
  - この札を廃棄する。廃棄したら、手札を公開し、手札にある名前の違う財宝の数だけ勝利点トークンを得る。
- 公開した手札は両方が見る。公開した財宝は、この後も使える。
- 廃棄を選んだ Investment は場にないので、Bank は数えない。
- Tiara で2回使い、1回目でこの札を廃棄した時、2回目も手札の廃棄と選択を行う。2回目に廃棄を選んでも、札が場にないので廃棄できず、公開もトークンもない（読み、Q-0170。Throne Room で Mining Village を使うと、2回目の廃棄とそのコインはないという `Intrigue~Rulebook~English~2022` の PDF 5 ページ目の裁定と同じ形である）。

### King's Court（コスト 7、Action、Prosperity-2022 p.5）

- 手札の Action（自分が Inheritance を買っていれば Estate を含む）を1枚選んで3回使ってもよい（任意）。Action の残り回数を使わない。1回を解決し切ってから次を使う。間に別の札は、使う札が指示する時のほかは使えない。
- King's Court で King's Court を使うと、手札の Action を3回まで別々に選び、それぞれを3回使う。同じ札を9回使うことはない。
- Duration を使うと、Throne Room と同じく、その Duration と一緒に場に残る（[seaside.md](seaside.md)）。次のターンの効果は3回分である。
- 選ぶのは手札の札なので、手札に Action がなければ何もない。
- コストが 7 なので、Way of the Mouse の脇の札にはできず、Band of Misfits、Overlord、Inheritance はふつう選べない。Quarry でコストが下がると Overlord と Inheritance は選べることがあるが、Band of Misfits は選べない（下の「Command の札と Way」）。
- 例: King's Court で Village を使うと、3枚引き、+6 Actions になる。

### Magnate（コスト 5、Action、Prosperity-2022 p.6）

- 手札を公開し、手札の財宝1枚につき +1 Card。
- 数えるのは公開した時の手札で、引いた財宝は数えない。財宝が 0 枚なら引かない。
- 公開した手札は両方が見る。

### Mint（コスト 5、Action、Prosperity-2022 p.6）

- 使うと、手札の財宝を1枚公開してもよい。公開したら、同じ名前の札を Supply から捨て札に獲得する。公開した札は手札に残り、その後で使える。
  - Supply にその札がない（山が空、Supply の外の札、混ざった山の一番上が別の札）時は、何も得ない。
- この札を獲得した時、自分の場の Duration でない財宝を全部廃棄する（必須）。手札の財宝は廃棄しない。
  - 得たコインは減らない。Collection、Hoard、Quarry、Tiara の「このターン」の効果も残る。
  - 自分のターンでなくても、自分の場が対象である。
  - Action フェイズに獲得した時は、ふつう場に財宝がない。
  - Duration を使い直して場に残る Tiara や Crown は Duration でないので廃棄する。使い直した分の後の効果は、ターンの終わりに失う（2025 年 2 月と 2026 年 4 月のエラッタのページ）。
- Watchtower は Mint の獲得に使える。Mint を廃棄しても山札の上に置いても、財宝の廃棄は働く。
- Tiara が場にあれば、財宝の廃棄の前後のどちらでも Mint を山札の上に置ける（p.6）。
- Possession のターンに操られた人が Mint を買うと、獲得するのは操る人なので、操られた人の財宝は廃棄しない。

### Monument（コスト 4、Action、Prosperity-2022 p.6）

- +2 コインと勝利点トークン1つ。

### Peddler（コスト 8、Action、Prosperity-2022 p.6）

- +1 Card、+1 Action、+1 コイン。
- 誰かの Buy フェイズの間、そのプレイヤーの場の Action の札1枚につき、コストが 2 下がる。0 未満にはならない。手札や山札の Peddler も同じである。
  - 数えるのは場の札の枚数で、使用の回数ではない。King's Court で Worker's Village を使えば、場の Action は2枚である。
  - Action でもある財宝（Crown）や、前のターンから残る Duration、Inheritance を買ったプレイヤーのターンに場にある Estate も数える。置いたまま使われた Supply の札は場にないので数えない（使った Command の札は数える）。
- Buy フェイズ以外（Action フェイズ、Night フェイズ、Clean-up）は 8 である。Buy フェイズは財宝の段を含む。

### Platinum（コスト 9、Treasure、Prosperity-2022 p.2）

- +5 コイン。効果も決定もない。山は 12 枚。
- Silver でも Gold でもないので、Corsair はこの札を廃棄しない。

### Quarry（コスト 4、Treasure、Prosperity-2022 p.6）

- +1 コイン。このターン、Action の札のコストは 2 下がる（0 未満にはならない）。Supply、場、山札、手札のどこにある札も下がる。
- 使用ごとに重なる。2枚なら King's Court は 3 である。Quarry 自身が場を離れても、ターンの終わりまで働く。
- ほかのコストの増減と重なる。Action の種別を持つ札が対象で、そのターンに Action である札（Inheritance の Estate）も含む。
- 財宝は Buy フェイズで使うので、ふつう Action フェイズの獲得の上限には効かない。

### Rabble（コスト 5、Action・Attack、Prosperity-2022 p.6）

- +3 Cards。他のプレイヤーは山札の上の3枚を公開する（足りなければ残りの下にシャッフルした捨て札を置く。それでも足りなければある分だけ）。
- 公開した Action と財宝を捨て、残りを好きな順で山札の上に戻す（戻す順は持ち主が決める）。
- Inheritance を買ったプレイヤーのターンには Estate も Action なので、公開した Estate は捨てる（[adventures.md](adventures.md) の Inheritance）。
- 公開した札は両方が知る。戻す順は持ち主だけが知る（Q-0072 の読みに合わせる）。
- 影響を受けない相手は公開しない。

### Tiara（コスト 4、Treasure、Prosperity-2022 p.6）

- +1 Buy（コインはない）。このターン、札を獲得した時、その札を山札の上に置いてもよい。手札の財宝を1枚選んで2回使ってもよい（任意）。
- 置くかは獲得ごとに決める。買った札にも、War Chest などで獲得した札にも使える。
- Tiara で Tiara を使うと、手札の財宝を2枚、それぞれ2回使う。1枚の財宝を4回使うことはない。
- 2回使うのは、同じ1枚の札である。場には1枚と数える。
- 効果の当てはめ: Bank は使用ごとに数える。War Chest は使用ごとに札の名前を指定させる。Collection と Hoard と Quarry は効果が2つ分になる。Anvil は2回捨てて2回獲得できる。Crystal Ball は2回見る。Investment は上の Investment の項にある。
- Duration の財宝（Astrolabe など）を使うと、その札と一緒に場に残る（[seaside.md](seaside.md) の Throne Room と同じ規則。[empires.md](empires.md) の Crown）。

### Vault（コスト 5、Action、Prosperity-2022 p.6）

- +2 Cards。手札を好きな数（0 枚でもよい）捨て、1枚につき +1 コイン。引いたばかりの札も捨てられる。
- その後、他のプレイヤーは手札を2枚捨てることを選んでもよい。2枚捨てたら1枚引く。
  - 手札が1枚の相手は、その1枚を捨てることを選べるが、引かない。手札がなければ何もない。
  - 山札が空なら、今捨てた2枚を含む捨て札を混ぜてから引く。
- Attack でないので Moat は働かない。相手に見えるのは、捨てた枚数と一番上の1枚だけである（Q-0009）。

### War Chest（コスト 5、Treasure、Prosperity-2022 p.7、p.3）

- 左隣のプレイヤーが札の名前を1つ言う。コスト 5 以下で、このターンに War Chest で名指されていない名前の札を1枚、Supply から捨て札に獲得する（対象があれば必須）。コインはない。
- 名指しは積み重なる。2枚目（か2回目の使用）は、そのターンの全部の名指しを避ける。ほかの方法では名指された札も獲得できる。
- Supply にない札の名前を言ってもよい。言う名前は両方が知る。
- 対象がなければ何も得ない（名指しは行う）。Potion や Debt をコストに持つ札は対象外である。
- コストはその時の値で読む。
- Possession のターンは、操られた人の左隣（2人戦では操る人）が名指し、操る人が獲得する札を選んで得る（読み）。
- エンジンで相手に選ばせる名前は、獲得の結果を変え得る Supply の札の種類でよい（読み、Q-0172）。

### Watchtower（コスト 3、Action・Reaction、Prosperity-2022 p.7）

- 使うと、手札が 6 枚になるまで1枚ずつ引く。すでに 6 枚以上なら引かない。山札と捨て札が尽きれば、そこで止まる。
- 札を獲得した直後に、手札の Watchtower を公開して、獲得した札を廃棄するか山札の上に置いてよい（任意）。Watchtower は手札に残る。
  - 自分の番でなくても、獲得の方法を問わず使える。獲得ごとに別に決める。1枚目が札を動かした後は、2枚目を公開しても動かす札がないので、エンジンは候補に出さない（仮定、Q-0410）。
  - 手札や山札の上に獲得する札（Mine、Artisan、Bureaucrat）にも使える。手札に獲得した Watchtower は、自分の獲得にも公開できる（読み）。
  - 廃棄した札も獲得はされたので、獲得で働く効果は働き、廃棄の能力も働く。
  - 札を公開するので、相手は手札に Watchtower があると知る。動かした先は両方が知る。
- 山札が空なら、置いた札が唯一の札になる。

### Worker's Village（コスト 4、Action、Prosperity-2022 p.7）

- +1 Card、+2 Actions、+1 Buy。

## Command の札と Way

- Prosperity の王国に Duration と Command の札はないので、条件はコストだけである。値引きがない時、Band of Misfits（自分の今のコストより安い札。ふつうは 5 より安い）と Inheritance の Estate（4 以下）が選べるのは Bishop、Clerk、Monument、Watchtower、Worker's Village である。Overlord（5 以下）は、これに Charlatan、City、Magnate、Mint、Rabble、Vault を加えて選べる（[dark_ages.md](dark_ages.md)、[empires.md](empires.md)、[adventures.md](adventures.md)）。
- 値引きがある時は次のとおりである。Quarry はそれを使ったターンの終わりまで（Villa で Action フェイズに戻った後も）、Peddler は Buy フェイズ（Crystal Ball で Command の札を使う時、Inheritance を買う時）に下がる。
  - Overlord と Inheritance は上限が固定なので、値引きで選べる札が増える。
  - Band of Misfits は自分も Action の札なので、Quarry で一緒に下がる（[dark_ages.md](dark_ages.md)、`engine/src/cards/dark_ages/band_of_misfits.rs`）。Quarry では選べる札が増えない。Band of Misfits のコストが 0 になると、何も選べない。
  - Peddler の値引きは Peddler だけに効く。場に Action が2枚以上（使っている Band of Misfits も数える）あれば、Band of Misfits のコストが 0 でない限り、Band of Misfits は Peddler を選べる。
- Way of the Mouse の脇の札にできる Prosperity の札は Watchtower だけである。脇の Watchtower は引くことだけを行い、獲得の反応はない（[menagerie.md](menagerie.md)）。
- 置いたまま使う使用は、区切り線の下の能力を持たない。Mint の獲得の能力、Clerk のターンの始めの使用、Watchtower の反応は、その使用からは働かない。
