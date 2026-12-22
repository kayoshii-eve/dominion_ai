# Prosperity のカード（第2版、王国25種と Platinum、Colony）

Prosperity 第2版の王国カード 25 種と、基本カードの Platinum、Colony の裁定を書く。`data/cards/prosperity/` の 27 件はこの 27 種である。エンジンはまだどれも動かさないので、ここが実装の拠り所になる。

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
- 札を買った後は、そのターンはもう財宝を使えない（p.3）。
- 「このターン」に続く効果（Collection、Hoard、Quarry、Tiara）は使用で登録し、札が場を離れても（Mint の廃棄など）ターンの終わりまで働く。使用の回数だけ重なる。
- Throne Room と King's Court は Action の札だけを扱う。財宝を2回使うのは Tiara と Crown（[empires.md](empires.md)）などである。
- 「財宝を全部出す」（Q-0006）で自動に使ってよい候補は、決定がなく害もない Platinum、Collection、Hoard、Quarry である（読み）。Anvil、Crystal Ball、Investment、Tiara、War Chest は決定があるので含めない。Bank は先に出すとコインが減るので含めない。Collection と Hoard と Quarry は、獲得する財宝（Anvil、War Chest）より先に使わないと、その獲得に働かない。

### 買うことと獲得すること

- 買うとは、Buy フェイズに購入を1つ使い、コストを払って札を獲得することである。獲得は、買う以外の方法（Anvil、War Chest、Expand、Attack の Curse など）でも起きる。
- この版で買うことだけを見るのは2つである。Grand Market は買えない条件を持ち、Hoard は買って獲得した勝利点カードだけに働く。ほかの効果（Collection、Mint、Tiara、Watchtower）は獲得の方法を問わない。
- 獲得で働く効果は、札が行き先に着いた後に働く。1回の獲得で複数が働く時は、獲得した人が順を選ぶ。2人にまたがる時はターンの持ち主から行う（[menagerie.md](menagerie.md) の獲得した時と捨てた時の能力）。
- 獲得した札を動かす効果（Watchtower、Tiara）は、その札が獲得してから動いていない時だけ動かせる（移動阻止、2019 年の規則の変更のページ）。先の効果が動かしていれば失敗する。札を動かさない効果（Collection、Hoard、Mint の廃棄）は、札が動かされた後でも働く。
- Possession のターンに操られた人が買うか獲得するはずの札は、操る人が獲得する（[alchemy.md](alchemy.md) の Possession）。操られた人は何も獲得していないので、その人の Collection、Hoard、Tiara は働かない。操る人の Watchtower は自分の獲得に使える。

### 1枚を何度も使う

- King's Court は Action を3回、Tiara は財宝を2回使う。1回の使用を解決し切ってから次を使う。使うたびに指示の全部を行い、Attack の反応の窓と Way の選択も使用ごとに開く。
- 使い直す札は場に1枚である。場の札の枚数を数える効果（Bank、Peddler）には1枚と数える。
- 1回目で札が場を離れても、後の使用は指示に従う。札自身を動かす指示だけが失敗する（[dark_ages.md](dark_ages.md)）。
- 一般の決まり（Throne Room を Throne Room で使う形、Duration と一緒に場に残る形）は [dominion.md](dominion.md) と [seaside.md](seaside.md) にある。

### ターン中に変わるコスト

- Quarry と Peddler はコストを下げる。下がるのはコインの部分だけで、0 未満にはならない。Potion と Debt は変わらない（[alchemy.md](alchemy.md) の +P を含むコストの比べ方）。
- 下げたコストは、どこにある札にも、どの目的にも効く。購入、獲得の上限、Expand と Forge と Bishop が読む廃棄した札のコスト、Command の札と Inheritance が選ぶ条件がそうである。
- コストは、効果がそれを読む時点の値である。廃棄した札は、廃棄置き場に移った後のコストを読む（2025 年 2 月のエラッタのページ）。
- Cheap などの他の増減と重なる。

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
- Charlatan を使う対局では、Curse はゲームを通じて、どこにあっても Curse であり財宝でもある。使っていない時も、誰も Charlatan を持たない時も同じである。
- 財宝の段で使うと +1 コイン。終了時は −1 点のままである。
- 財宝としての扱いは次に及ぶ。Mint は場の Curse を廃棄し、手札の Curse を公開して Curse を獲得できる。Magnate と Bank と Investment は数える（Investment では「Curse」という1つの名前）。Anvil で捨てられる。Crystal Ball で使える。Tiara で2回使える。Rabble は公開した Curse を捨てさせる。Mine は廃棄でき、Bandit は銅貨でない財宝として廃棄できる。
- Curse を使うことは財宝の使用で、Action の使用でないので、Way は使えない。
- エンジンには、札の種別が対局の王国で変わる仕組みと、Curse の使用が要る。

### City（コスト 5、Action、Prosperity-2022 p.4）

- +1 Card、+2 Actions。空の Supply の山が1つ以上あれば、さらに +1 Card。2つ以上あれば、加えて +1 Buy と +1 コイン。3つ以上でも増えない。
- 使った時に数え、後で山が空になったり戻ったりしても、得たものは変わらない。使い直すたびに数え直す。
- 数えるのは Supply の山だけで、Spoils などの Supply の外の山は数えない。

### Clerk（コスト 4、Action・Reaction・Attack、Prosperity-2022 p.4）

- +2 コイン。手札が 5 枚以上の他のプレイヤーは、手札を1枚、山札の上に置く（必須。どれを置くかは置く人が選ぶ）。
- 置いた札は公開しない。相手には枚数だけが分かる。山札が空なら、その札が山札の唯一の札になる（シャッフルしない）。
- 自分のターンの始めに、手札の Clerk を使ってもよい。何枚でも1枚ずつ使え、Action の残り回数を使わない。
  - これは Action の使用である。Attack の反応の窓が開き、Way を選べ、Royal Carriage で使い直せる。札は場に出て、そのターンの Clean-up で捨てる。
  - ほかのターンの始めの効果（Caravan の引きなど）と順を選べる。その引きで手に来た Clerk も使える（読み、Q-0171）。
  - Band of Misfits、Overlord、Inheritance の Estate は、ターンの始めに Clerk として使えない。場に出さずに使う札では、区切り線の下の能力は働かない（[menagerie.md](menagerie.md)）。

### Collection（コスト 5、Treasure、Prosperity-2022 p.4）

- +2 コイン、+1 Buy。このターン、Action の札を獲得するたびに勝利点トークン1つを得る。
- 方法を問わない。複数枚と使い直しは重なる（2枚なら1回の獲得で 2 つ）。
- 使う前の獲得には働かない。種別は獲得した時のもので見る。獲得した札を Watchtower で廃棄しても得る。

### Colony（コスト 11、Victory、Prosperity-2022 p.2）

- 10 点。2人戦の山は 8 枚。山が空になったターンの終わりにゲームが終わる（上の Platinum と Colony）。

### Crystal Ball（コスト 5、Treasure、Prosperity-2022 p.4、p.3）

- +1 コイン。山札の上の1枚を見る（山札が空なら捨て札をシャッフルする。どちらも空なら何もない）。次のどれか1つをしてもよい: 廃棄する、捨てる、Action か財宝なら使う。どれもしなければ山札の上に残る。
- 見た札は持ち主（と操る人）だけが知る。廃棄、捨てる、使うことは両方が見る。
- 使った札は場に出る。Action の残り回数は使わない。
- Buy フェイズに Action を使って +Actions を得ても、Action をさらに使えるようにはならない。引いた財宝は、まだ札を買っていないので使える。
- Buy フェイズの Action の使用でも、Way と反応の窓は働く。買っていないので購入には数えない。
- 使った札が Duration でも、Crystal Ball は1回しか使っていないので、そのターンの Clean-up で捨てる（読み。[seaside.md](seaside.md) の場に残る期間の決まりからの当てはめ）。
