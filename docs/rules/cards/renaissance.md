# Renaissance の王国カード、Artifact、Project（全50種）

2人戦の対局に入る Renaissance の札を全部扱う。王国カード 25 種、王国カードに付く Artifact 5 種、Project 20 種である。このうちエンジンが動かすのは、王国カードの Acting Troupe、Ducat、Experiment、Flag Bearer、Hideout、Inventor、Lackeys、Mountain Village、Old Witch、Priest、Recruiter、Scholar、Sculptor、Seer、Silk Merchant、Spices、Villain、Artifact の Flag、Project の Barracks、Fair、Sewers である（Key はエンジンにあるが、与える札がまだないので対局には出ない）。カードの文面は写さず、私たちの言葉で書く。コストと種別は `data/cards/renaissance/` による。

主な出典は `sources/rulebooks/text/Renaissance~Rulebook~English~2021.txt` と同じ PDF で、以下「p.N」は PDF のページ番号である。コインの数は PDF の画像で読んだ。このルールブックより後の変更は、次の資料に従う。どれもリポジトリに入れない。

- ユーザーが提供した日本語のドミニオン wiki の、2019 年の規則の変更のページ: Command の札と Lantern
- 同じ wiki の 2021 年版のエラッタのページ: 札を使い直す決まり、Exploration の文面
- 同じ wiki の 2022 年版エラッタのページ: Exploration、Innovation、Experiment、「Buy フェイズの終了時」の誘発
- 同じ wiki の追加ターンに関する 2023 年のエラッタのページ: Fleet は変わらない
- 同じ wiki の 2024 年版エラッタのページ: Scepter
- 同じ wiki の 2025 年 2 月のエラッタのページ: 場を離れた Duration、Command の札と Way が選べる札
- `Cornucopia_&_Guilds~Rulebook~English~2024.pdf`（以下 C&G 2024）: Baker の準備と Ferryman の山（PDF 2 ページ目）、Coffers を使える時（PDF 3 ページ目）
- `Dominion-Menagerie-Rules.pdf` の PDF 7 ページ目: Buy フェイズの始めの能力の繰り返し
- `Dominion-Alchemy-Rules.pdf` の PDF 6 ページ目と `Alchemy~Rulebook~English~2021.pdf` の PDF 7 ページ目: 追加ターンと同点の判定

出典が直接書かず、書かれた決まりから私たちが読んだことには「読み」と書く。決まらない点は[未決の質問](../open-questions.md)の ID を添える。

## 共通の決まり

### 準備

- Project は Supply に含めない横向きの札で、王国の10山とは別に並べる。通常の対局では、Event や Landmark などと合わせて2枚までが推奨である（p.2）。各プレイヤーは Project 用のキューブを2個持つ。
- Coffers か Villagers を使う札があれば、各プレイヤーがマットを持つ。始めの数はどちらも 0 である（p.2）。ただし Baker を使う対局では、各プレイヤーが Coffers 1個で始める（C&G 2024 の PDF 2 ページ目）。
- Artifact は、それを与える王国カードがある対局でだけ出す（p.2）。始めは誰も持たない。
- 王国カードはどれも10枚の山で、2人戦で枚数が変わる山はない。

### Coffers と Villagers

- 「+1 Coffers」「+1 Villager」は、自分のマットの該当する側にトークンを1個置く。トークンの数に上限はない（p.3）。
- Coffers のトークンは、1個を戻すごとに +1 コインになる。自分のターンならいつでも使える（C&G 2024 の PDF 3 ページ目）。p.3 は Buy フェイズの買う前に限るが、これは古い。
- Villagers のトークンは、自分の Action フェイズの中で1個を戻すごとに +1 アクションになる（p.3）。Action が 0 になった後でも使って続けられる。Buy フェイズでは使えない。Villa などで Action フェイズに戻れば、また使える。
- どちらも何個でもまとめて使える（p.3）。使うかは持ち主の任意で、残したトークンは後のターンに持ち越す。相手のターンには使えないが、相手のターンに得ることはある（Academy、Lackeys、Patron など）。
- 両方のプレイヤーが、全員のトークンの数をいつでも見られる（読み: マットの上の物理的な部品である）。
- Pirate Ship のマットや Sinister Plot など、別の場所に置いたトークンはコインやアクションにできない（p.3）。
- Possession のターンに操られた人が得るトークンは、操られた人のものである（[alchemy.md](alchemy.md) の Possession の今の規則 10）。ただし、そのターンの獲得は操る人の獲得になり、獲得した時の能力は操る人に働く（同じ節の 7 と 9）。この獲得による Spices、Silk Merchant、Lackeys のトークンは操る人のものである。そのターンに操られた人の Coffers と Villagers を使うかは、操る人が決める（同じ節の 5 と 10 からの読み、Q-0203）。

### Artifact

- Artifact は札の能力で、同じものを持てるのは1人だけである。取る時、相手が持っていれば相手から取る。持っている間だけ能力があり、取られた時になくす（p.3）。
- 自分がもう持っているものを取るのは何も起こさない（Key の例は p.7）。
- 持ち主は公開情報である。Artifact は札の山に属さず、デッキに入らず、得点にならず、獲得でもない。そのため獲得の時の効果は働かない（読み）。
- Possession のターンに、操られた人が指示に従って Artifact を取る時（Border Guard、Treasurer、Swashbuckler など）は、持ち主は操られた人である（札の獲得ではないので操る人に回らない。読み、Q-0203）。そのターンの獲得で働く能力は別である。獲得された Flag Bearer の Flag は操る人が取る（[alchemy.md](alchemy.md) の Possession の今の規則 7、9）。
- 能力は、同じ時に働く他の効果と同じく、持ち主が順を選ぶ（[turn-structure.md](../turn-structure.md) の窓の決まり W1）。
- Artifact は Flag、Horn、Key、Lantern、Treasure Chest の5種で、下の「Artifact」の節に書く。

### Project

- Project は Buy フェイズに、Buy を1つと表示のコストのコインを使って買い、自分のキューブを1個置く。以後、対局の終わりまでその能力を持つ（p.3）。
- 同じ Project には1人1個までで、置いたキューブは外せない。1人は対局を通して2個までしか置けない。2枚を超える Project があっても同じである（p.3）。2人が同じ Project を持てる。
- コインが足り、Buy があり、Debt がなく、キューブが残っていれば、1ターンに何枚でも買える（p.3 の Buy を使う決まりと Debt の決まりからの読み）。
- Project を買うのは札の購入でも獲得でもない。札のコストを下げる効果（Inventor、Canal など）は Project に効かず、Exploration の判定にも数えない（p.3）。Project を買った後は、そのターンに財宝を出せないと読む（札や Event を買った後と同じ。[turn-structure.md](../turn-structure.md) の手順 5）。
- どの Project を誰が持つかは公開情報である。
- 能力は買った瞬間から働く。「ターンの始め」の能力は次のターンからで、Barracks と Fair は買ったターンには何も与えない。Canal、Capitalism、Academy、Guildhall、Road Network、Sewers、Star Chart は直ちに働き、Exploration と Pageant は買ったターンの Buy フェイズの終わりにも働く（p.8 の Exploration の例）。
- 複数の Project を持つと、どれも別々に働く。同じ時に働く能力（ターンの始め、獲得の時、廃棄の時、Duration の効果、Key、Reserve の呼び出しを含む）は、持ち主が1つずつ順を選ぶ（窓の決まり W1）。必須の能力は省けない。ある能力の結果を次の能力が使える（City Gate で山札の上に戻した札を Piazza が使う、など）。
- Possession のターンは操られた人のターンなので、操られた人の Project が働き、順と任意の選択は操る人が決める。操る人の Project は、操る人自身に条件が起きれば働く（札の獲得で Academy と Guildhall、Attack を受けての廃棄で Sewers）。「自分のターンの間」や「自分のターンの始め」の能力（Canal、Capitalism、Citadel、Innovation など）は働かない（[alchemy.md](alchemy.md) の Possession の今の規則 5、6、7 と合わせた読み）。Possession のターンに Project を買うと、キューブは操られた人のもので、払うのは操られた人のコインである（Q-0203）。
- 追加ターン（Outpost のターンなど）でも、「ターンの始め」の能力は働く。「ターンごとに1度」の能力は、追加ターンでもう1度使える。

### 追加ターン: Fleet

追加のターンを与える Renaissance の札は Fleet だけである。Project が追加のフェイズを与えることはない。Fleet の手順は下の Fleet の項に書く。ふつうの追加ターンの順と制限は [turn-structure.md](../turn-structure.md) にある。

### Duration と脇に置く札

- Renaissance の Duration は Cargo Ship と Research である。場に残る期間、Throne Room で2回使った時、場を離れた時の決まりは [seaside.md](seaside.md) の共通の決まりと同じである（p.4 も、することが残る間は場に残ると書く）。Scepter が同じターンに使った Duration をもう1度使うと、Scepter もその Duration が場を離れるまで場に残る（p.4、p.7）。
- 脇に置いた札は持ち主の札で、終了時に数える。Cargo Ship の脇の札は表向きで、全員が見る。Research の脇の札は裏向きで、持ち主だけが見て、相手は枚数だけを知る（p.6）。Possession の操る人は、操られた人の裏向きの脇の札を見られる（[alchemy.md](alchemy.md) の Possession の今の規則 4、Q-0062）。
- 脇に置いた札を次の自分のターンの始めに手札に加えるのは必須である。次のターンは追加ターンでも Possession のターンでもよい。

### Command の札と Way

- Band of Misfits と Inheritance（コスト4以下）、Overlord（コスト5以下）、Way of the Mouse（コスト2か3）が選べるのは、命令でも Duration でもない Action である（2025 年 2 月のエラッタのページ、[dark_ages.md](dark_ages.md)、[empires.md](empires.md)、[adventures.md](adventures.md)、[menagerie.md](menagerie.md)）。この拡張で当てはまる札は次の表のとおり。Cargo Ship と Research は Duration、Ducat、Spices、Scepter は Action でない。

| コスト | 札 | 選べる側 |
|---|---|---|
| 2 | Border Guard、Lackeys | 4つ全部 |
| 3 | Acting Troupe、Experiment、Improve | 4つ全部 |
| 4 | Flag Bearer、Hideout、Inventor、Mountain Village、Patron、Priest、Silk Merchant | Band of Misfits、Inheritance、Overlord |
| 5 | Old Witch、Recruiter、Scholar、Sculptor、Seer、Swashbuckler、Treasurer、Villain | Overlord |

- これらの使い方では札は場に出ない。自分を動かす指示（Acting Troupe、Experiment）は失敗し、「自分を獲得した時」「自分を廃棄した時」の能力（Lackeys、Flag Bearer、Silk Merchant、Experiment）は働かない。Border Guard の Horn は、場の札が Border Guard でないので働かない。
- Way of the Ox などの Way は、Renaissance の Action の使用にも使える。Way を選ぶと、札の指示は（自分を動かす指示も）行わない。

### Throne Room と Royal Carriage

- Throne Room、Royal Carriage、Scepter、Citadel は指示をもう1度行う。任意の選択は毎回選び直す。Inventor の値下げ、Priest の廃棄の加算、Improve の廃棄の機会は、行うたびに積み重なる。
- 自分を廃棄した Acting Troupe と、山に戻った Experiment は場にないので、Royal Carriage を呼べず、Scepter でも選べない。

## 王国カード

### Coffers と Villagers を得る札

- **Acting Troupe**（コスト 3、Action、p.5）: +4 Villagers。その後、この札を廃棄する（必須）。
  - 廃棄できない時（Throne Room の2回目、Band of Misfits などで使った時）も +4 Villagers は得る（p.5）。Throne Room では +8 で、廃棄は1回である。
  - 廃棄は Sewers と Priest を働かせる（p.6、p.9）。
  - 同じ札を Band of Misfits などで使うと廃棄されないので、繰り返し +4 Villagers を得られる。Way of the Mouse の脇の札でも同じである。
- **Ducat**（コスト 2、Treasure、p.5）: コインは出さない。+1 Coffers、+1 購入。
  - この札を獲得した時、手札の Copper を1枚廃棄してよい（任意）。自分のターンでなくても働く。手札に Copper がなければ何も起きない。
- **Lackeys**（コスト 2、Action、p.6）: 2枚引く。この札を獲得した時、+2 Villagers（使った時ではない。相手のターンに獲得した時も同じ）。
  - 引いた札は持ち主だけが知る。
- **Silk Merchant**（コスト 4、Action、p.7）: 2枚引き、+1 購入。この札を獲得した時と廃棄した時、+1 Coffers と +1 Villager。
  - 廃棄の報酬は廃棄した人が得る。相手のターンでも同じである（p.7）。相手の Attack で自分の Silk Merchant を廃棄する時は、持ち主が廃棄すると読む。
  - Lurker で Supply の Silk Merchant を廃棄すると、Lurker を使った人が得る（廃棄した人、という同じ決まりの読み）。
- **Spices**（コスト 5、Treasure、p.7）: +2 コイン、+1 購入。この札を獲得した時、+2 Coffers。
- **Recruiter**（コスト 5、Action、p.6）: 2枚引き、手札を1枚廃棄する（必須）。廃棄した札のコストの1コインにつき +1 Villager。
  - Potion と Debt の分は数えない（p.6）。コストは廃棄した時の今の値（Inventor、Canal で下がる）。
  - 引いた後の手札が空なら、何も起きない。Silver を廃棄すると +3 である（p.6）。
- **Sculptor**（コスト 5、Action、p.7）: Supply からコスト4コイン以下の札を1枚、手札に獲得する（対象があれば必須。行き先も必ず手札）。獲得した札が Treasure なら +1 Villager。
  - 捨て札にでなく手札に獲得する。Nomad Camp のように獲得先が決まった札も手札に行く（p.7）。
  - 対象がなければ何もしない。Possession のターンは獲得が操る人に回り、札を見て働く部分（Villager）は起きない（[alchemy.md](alchemy.md) の Possession の今の規則 7、8）。
  - Capitalism の下では、+コインを書いた Action も Treasure である。
- **Villain**（コスト 5、Action・Attack、p.7）: +2 Coffers。相手のうち手札を5枚以上持つ人は、コストが2コイン以上の札を自分で1枚選んで捨てる。当てはまる札がなければ、手札を公開する。
  - コストは今の値で見る。Canal の持ち主のターンなら Estate は1コインになり、対象にならない（p.8）。Potion だけのコストと、Debt だけのコストは、コインが0なので対象にならない。
  - Moat などで影響を受けない人は何もしない。Villain の持ち主の +2 Coffers は関係なく得る。
  - 捨てた札は公開される。捨てる時に「公開」という指示はないので、捨てた Patron は Coffers にならない（p.6）。一方、当てはまる札がなくて手札を公開する時、手札の Patron は Coffers を得る。
  - 手札が4枚以下なら何もせず、公開もしない。
- **Swashbuckler**（コスト 5、Action、p.7）: 3枚引く。引いた後で捨て札に札があれば、+1 Coffers を得て、その後で自分の Coffers が4個以上なら Treasure Chest を取る。
  - 引く途中でシャッフルすれば捨て札は空になり、何も得ない。捨て札が空なら Treasure Chest も取れない（p.7）。
  - 数えるのは、今得た1個を含む Coffers の数である。Villagers は数えない。
  - 取らない選択はできない。すでに持っていれば何も起きない。
  - Throne Room で使うと、引いて調べることを2回行う。

### 獲得した時と廃棄した時に働く札

- **Experiment**（コスト 3、Action、p.5）: 2枚引き、+1 アクション。この札を元の山に戻す（必須）。元の山は Supply の外のこともある（Ferryman の山。2022 年版エラッタのページ）。この札を獲得した時、もう1枚の Experiment を獲得する（その1枚は更に別の1枚を連れてこない）。
  - 2枚目は、1枚目が手札や山札の上に獲得された時も、捨て札に獲得する（p.5）。山が空なら2枚目はない。Ferryman の山にある時も2枚目はない（その山の札は Ferryman の獲得でしか得られない。C&G 2024 の PDF 2 ページ目）。
  - 2枚目もふつうの獲得で、Academy などの獲得の効果が働く。
  - 場にない時（Throne Room の2回目、Band of Misfits、Necromancer など）は山に戻せない（p.5）。2回目も引いて +アクションを得る。
  - 山に戻すのは獲得でも廃棄でもない。戻した札で山は空でなくなり、終了判定はその時の Supply の山で行う（Supply の外の山は数えない）。
- **Flag Bearer**（コスト 4、Action、p.5）: +2 コイン。この札を獲得した時と廃棄した時、Flag を取る。
  - 廃棄した人が取る。誰のターンでも同じである（p.5）。Possession のターンに獲得した時は、操る人が取る（[alchemy.md](alchemy.md) の Possession の今の規則 9）。相手の Attack で廃棄させられた時の扱いは Silk Merchant と同じ読みである。
  - 1つの効果の中で2人が順に取る時は、後に能力を処理した人のもとに残る。相手の廃棄の窓の中で獲得した時も同じである（Q-0431）。
  - すでに持っている人がもう一度取っても何も起きず、ログに出ない（Q-0430）。

### 手札や山札を動かす札

- **Border Guard**（コスト 2、Action、p.5）: +1 アクション。山札の上から2枚を公開し、1枚を選んで手札に加え、残りを捨てる。2枚とも Action なら、Lantern か Horn を取る。
  - Lantern を持つ間は、3枚を公開して1枚を手札に加え、残り2枚を捨てる。Artifact は3枚とも Action の時の Horn だけで、取るかは任意である。何も取らなくてよい（p.5、ユーザーの回答、2026-12-23）。
  - Lantern を持たない人は、Horn を持っていても、Lantern と Horn のどちらを取るか選ぶ（Horn を選べば何も変わらない）。
  - 公開が2枚（Lantern があれば3枚）に足りなければ、どの Artifact も取れない。p.5 は Artifact を取らないことだけを書く。公開できた札があれば1枚を手札に加え、何もなければ何もしないと読む。
  - Artifact は取ったターンから働く（p.5）。Lantern は、Border Guard を使う人の能力なので、Command で使った Border Guard にも働く（2019 年の変更のページ）。
  - 公開した札、手札に加えた札、捨てた札は全員に見える。2枚捨てる時の捨て札の一番上は、ふつうのまとめ捨てと同じである（Q-0009）。
  - 公開した中の Patron は Coffers になる（p.6）。
  - Lantern を持って Throne Room で使うと、2回とも3枚を公開する。
- **Cargo Ship**（コスト 3、Action・Duration、p.5）: +2 コイン。このターンに1回だけ、札を獲得した時にそれを表向きに脇に置いてよい。次の自分のターンの始めに手札に加える（必須）。
  - 次に獲得した札でなくてもよい。置くかは獲得のたびにその場で決める。前の獲得を見送って後の獲得を置けるが、後から前に獲得した札を選ぶことはできない（p.5）。
  - 脇に置かなければ、そのターンの Clean-up で捨てる（p.5）。置いたなら、札を手札に加えるターンまで場に残る。
  - 獲得した札が先に別の効果で動いていれば脇に置けない（移動阻止）。手札や山札の上に獲得した札も、動かされていなければ置ける。脇に置く前にあった能力（獲得の時の効果）は、順を選んで先に使える。
  - 相手のターンの獲得には使えない（このターンの効果である）。Possession のターンに操られた人が獲得するはずの札は、操る人に回るので置けない。
  - Throne Room で使うと、2回分の「1回」を持ち、別々の2枚を置ける。
- **Hideout**（コスト 4、Action、p.5）: 1枚引き、+2 アクション。手札を1枚廃棄する（必須）。廃棄した札が Victory なら Curse を1枚獲得する。
  - 引いた後に手札がなければ、廃棄もしない。Curse の山が空なら獲得しない。
  - Curse は Victory ではない（p.5）。Action や Treasure と兼ねる Victory の札は Victory である。
- **Improve**（コスト 3、Action、p.5）: +2 コイン。このターンの Clean-up の始めに、このターン場から捨てるはずの Action を1枚廃棄してよい。廃棄したら、コストがそれよりちょうど1コイン高い札を獲得する（対象があれば必須）。
  - 対象は Clean-up で捨てる Action だけである。場に残る Duration と、Action でない札は選べない。そのターンで捨てる Duration は選べる。Improve 自身も選べる（p.5）。
  - 廃棄と獲得は、Clean-up の始めの他の効果と順を選ぶ。捨てる前なので、廃棄の時の効果（Sewers、Priest、Flag Bearer）はここで働き、Flag Bearer の廃棄で取った Flag は、このターンの手札の引きに効く（Clean-up の順からの読み）。
  - 獲得する札は Action でなくてよい。Potion と Debt の分は廃棄した札と同じ札に限ると読む。コストは Clean-up の時の値（Inventor の値下げ込み）。Improve が2回使われると機会は2回である。
  - Command で使った Improve も、その使用が設定した機会は残ると読む（使用の指示の一部で、場にある間の能力ではない）。
  - 捨てるはずの札は公開情報で、廃棄と獲得も公開する。
- **Inventor**（コスト 4、Action、p.6）: Supply からコスト4コイン以下の札を1枚獲得する（対象があれば必須）。その後、このターンの間、全ての札のコストが1コイン下がる。
  - 先に獲得し、獲得の効果が済んでから値下げする。対象がなくても値下げする。
  - 値下げは全ての札（Supply、手札、山札、場）に効き、0より下がらない。使うたびに重なる（p.6）。Project と Event は札ではないので下がらない（p.3）。
  - 獲得した札の行き先は捨て札である。2枚目の Inventor で Duchy（4コインになる）を得るなど、値下げは次の Inventor にも効く（p.6）。
- **Mountain Village**（コスト 4、Action、p.6）: +2 アクション。捨て札を全部見て、1枚を手札に加える。できなければ代わりに1枚引く。
  - 捨て札が1枚でもあれば、引く方は選べず、必ず1枚を取る（p.6）。
  - 捨て札の中身を見るのは持ち主だけで、取った札は公開しない（[dominion.md](dominion.md) の Harbinger と同じ読み）。取った後の一番上の札は [turn-structure.md](../turn-structure.md) の手順 8 の決まりに従う。捨て札の残りの順は意味を持たない（p.6）。
- **Old Witch**（コスト 5、Action・Attack、p.6）: 3枚引く。他の各プレイヤーは Curse を1枚獲得し、その後で手札の Curse を1枚廃棄してよい。
  - Curse の山が空でも、廃棄の機会はある（p.6）。廃棄できるのは手札の Curse で、今獲得した札（捨て札にある）ではない。
  - Moat などで影響を受けない人は、獲得も廃棄もしない（p.6）。
  - 手番の順に1人ずつ、獲得と廃棄を済ませる。相手の廃棄は公開する。相手の Sewers は働く。Priest は働かない（自分の廃棄だけ）。
- **Patron**（コスト 4、Action・Reaction、p.6）: +1 Villager、+2 コイン。
  - 「公開」という指示で自分の札を公開した時、公開した Patron 1枚につき +1 Coffers を得る（必須。公開するたび）。公開という語のない場面（相手に見えるだけ、捨てる、廃棄する）では得ない（p.6）。
  - 誰のターンでも働く。自分や相手の指示で手札や山札の上を公開した時（Border Guard、Seer、Piazza、Bureaucrat の公開など）に働く。
  - Reaction だが Attack を防がず、手札から見せることを選ぶものではない。
- **Priest**（コスト 4、Action、p.6）: +2 コイン。手札を1枚廃棄する（必須）。その後このターンの間、札を廃棄するたびに +2 コイン。
  - この使用の廃棄自体には加算しない。手札が空でも、後の加算は設定される。
  - 廃棄の出どころを問わない（手札でなくてもよい。Acting Troupe の自己廃棄、Lurker の Supply の廃棄を含む）（p.6）。
  - 使うたびに重なる。同じ Priest を Scepter などで2回使っても重なる。2枚使って Copper を2枚廃棄すると、合計6コインである（p.6）。
  - この使用の廃棄で働いた Sewers の廃棄は、この使用の加算を設定する前に起きるので、この使用の分は加算しない（p.6）。先に使った Priest の加算は、その Sewers の廃棄にも働く。後の Sewers の廃棄には、この使用の分も加算する。
  - 自分のターンの間だけ働き、相手の手札の廃棄は数えない。
- **Research**（コスト 4、Action・Duration、p.6）: +1 アクション。手札を1枚廃棄する（必須）。廃棄した札のコストの1コインにつき、山札の上の札を1枚、裏向きに脇に置く。次の自分のターンの始めにそれらを手札に加える。
  - 山札が足りなければ、シャッフルして置ける分だけ置く（p.6）。
  - コストが0か、Potion と Debt だけ、または手札が空で何も置かないなら、そのターンの Clean-up で捨てる。
  - Throne Room では廃棄と脇に置くことを2回行う。脇の札はまとめて次のターンに戻る。
- **Scholar**（コスト 5、Action、p.7）: 手札を全部捨て、7枚引く。
  - 手札が空でも引く。引く途中のシャッフルには捨てた札も入る（p.7）。
  - まとめ捨ての公開は Q-0009 の決まりによる。
- **Seer**（コスト 5、Action、p.7）: 1枚引き、+1 アクション。山札の上から3枚を公開し、コスト2から4コインの札を全部手札に加え、残りを好きな順で山札の上に戻す。
  - Potion や Debt を含むコストは範囲に入らない（p.7）。コストは今の値で見る。
  - 3枚に足りなければシャッフルし、公開できた分で行う。手札に加えるのは必須で、選べるのは戻す順だけである。
  - 公開した札は全員に見える。戻す順は持ち主だけが知る（読み）。公開した Patron は Coffers になる。
- **Treasurer**（コスト 5、Action、p.7）: +3 コイン。次のどれか1つを選ぶ: 手札の Treasure を1枚廃棄する。廃棄置き場の Treasure を1枚手札に獲得する。Key を取る。
  - できない選択肢も選べ、その時は何もしない（読み）。Key は持っていても選べる（p.7）。
  - 廃棄置き場から獲得すると、獲得の効果（Ducat、Spices、Flag Bearer など）が働く（p.7）。Possession のターンはその獲得は操る人に行く。
  - Capitalism の下では、+コインを書いた Action も Treasure として廃棄や獲得ができる（p.8）。
  - 選んだ結果は全員に見える。

### Treasure かつ Command の札

- **Scepter**（コスト 5、Treasure・Command、p.7）: 使う時に次のどちらかを選ぶ: +2 コイン。このターンに使い、まだ場にある Command でない Action を1枚、もう1度使う。
  - Command の札は選べない（2024 年版エラッタのページ）。Throne Room や Crown は選べる。
  - 前のターンから場に残る Duration は選べない。このターンに使った Duration を選ぶと、Scepter もその Duration が場を離れるまで残る（p.7）。
  - 使い直しは Action を消費しない。Way も選べる（使用なので）。使い直す対象がなければ、何も起きない。
  - Buy フェイズに +アクションを得ても Action は使えない。引いた Treasure は、まだ何も買っていなければ使える（p.7）。
  - まとめて財宝を出すモードは Scepter を出さない（選択がある）。

## Artifact

Artifact にはコストがない。

- **Flag**（Artifact、p.5）: Clean-up で次の手札を引く時、1枚多く引く。手札が5枚でない時も足す（Outpost の次の手札は4枚）（p.5）。
  - Clean-up で引く前に取れば、その引きに効く（Improve の廃棄、Flag Bearer の獲得）。引いた後に取れば次の Clean-up から。
  - 持ち主が Flag を持つ Possession のターンは、そのターンの手札の引きに効く（持ち主は操られた人）。
- **Horn**（Artifact、p.5）: 1ターンに1度、場から Border Guard を捨てる時に、それを山札の上に置いてよい（任意）。
  - Clean-up で場から捨てる時は次の手札を引く前なので、その札を引き直せる。場の Border Guard が何枚でも1枚だけである。
  - 「場から捨てる」時だけで、手札からの捨ては含まない。Command で使った場合は、場の札が Border Guard でないので働かない。
  - 山札の上に置くことは全員に見える。取ったターンから働く（p.5）。
- **Key**（Artifact、p.7）: 持ち主のターンの始めに +1 コイン。
  - 取ったターンには働かない（始めは過ぎている）（p.7）。取られればそれ以降のターンには働かない。
- **Lantern**（Artifact、p.5）: 持ち主の使う Border Guard は3枚を公開し2枚捨てる（詳しくは Border Guard の項）。
- **Treasure Chest**（Artifact、p.7）: 持ち主の Buy フェイズの始めに Gold を1枚獲得する（必須）。
  - 取ったターンが Action フェイズなら、そのターンの Buy フェイズから働く（p.7）。Buy フェイズの始めが過ぎた後に取れば、次のターンから。
  - Villa などで Buy フェイズが2回始まれば、2回獲得する（Buy フェイズの始めの能力は、戻った後の Buy フェイズでもう1度働く。Dominion-Menagerie-Rules の PDF 7 ページ目）。
  - Gold の山が空なら何もしない。
  - 持ち主が操られるターンの Gold は、操る人が得る（[alchemy.md](alchemy.md) の Possession の今の規則 7）。

## Project

特に書かなければ、持ち主のターンに働き、置いたキューブは公開情報である。

- **Academy**（コスト 5、Project、p.8）: Action を獲得した時、+1 Villager。どう獲得しても働き（p.8）、相手のターンでも働く。Capitalism などで複数の種別を持つ札も Action なら数える。
- **Barracks**（コスト 6、Project、p.8）: 持ち主の各ターンの始めに +1 アクション。
- **Canal**（コスト 7、Project、p.8）: 持ち主のターンの間、全ての札のコストが1コイン下がる（0より下がらない）。Inventor などと重なる。Event と Project は下がらない。持ち主のターンの Villain は Estate を対象にできない（p.8）。
- **Capitalism**（コスト 5、Project、p.8）: 持ち主のターンの間、文面に +コイン がある Action は、どこにあっても Treasure でもある。
  - 「+コイン」がない金額だけの札（Inventor の上限の4コインなど）は当たらない（p.8）。
  - この拡張の当てはまる Action は Cargo Ship、Flag Bearer、Improve、Patron、Priest、Treasurer で、Spices と Scepter は初めから Treasure である。他の拡張の札は、札ごとの文面による。
  - 持ち主は Buy フェイズの財宝として、何枚でも使える（Action を消費しない）。買った後は出せない。使うとその使用は Action であり Treasure である（p.8）。Action フェイズにも Action として使える。
  - Buy フェイズで +アクションを得ても Action は使えない（p.8）。
  - 効果は相手の札にも及ぶ（持ち主が Bandit を使うと、相手の Improve も Treasure として廃棄の対象になる。相手が Capitalism を持つかは関係ない）（p.8）。相手のターンには及ばない。
- **Cathedral**（コスト 3、Project、p.8）: 持ち主の各ターンの始めに、手札を1枚廃棄する（必須）。手札が空なら何もしない。外せない（p.8）。廃棄は公開する。
- **Citadel**（コスト 8、Project、p.8）: 持ち主の各ターンで最初に Action を使う時、解決した後にもう1度使う（必須）。
  - そのターンの最初の Action の使用なら、どのフェイズでも働く（Capitalism で Buy フェイズに使った札も）（p.8）。
  - Throne Room が最初なら Throne Room を使い直す（Throne Room が使う札は最初ではない）。
  - 使い直しは Action を消費せず、Way を選べる。1回目を使えた札は、場を離れていても使い直す（2021 年版のエラッタのページ）。
  - Duration を2回使うことになる。次のターンにその2回分を忘れない（p.8）。
  - Royal Carriage と同じ時に並び、持ち主が順を選ぶ（読み）。
  - 最初の Action の後に Citadel を買っても、そのターンの働きはない。
- **City Gate**（コスト 3、Project、p.8）: 持ち主の各ターンの始めに、1枚引き、その後で手札の1枚を山札の上に置く（必須）。置いた札は持ち主だけが知る。引けなくても、手札があれば置く。手札が空なら置かない。
- **Crop Rotation**（コスト 6、Project、p.8）: 持ち主の各ターンの始めに、手札の Victory の札を1枚捨ててよい。捨てれば2枚引く。引く途中のシャッフルには捨てた札も入る（p.8）。
- **Exploration**（コスト 4、Project、p.8）: 持ち主の Buy フェイズの終わりに、その Buy フェイズの中で札を獲得していなければ、+1 Coffers と +1 Villager。
  - 判定は「獲得」である（2022 年版エラッタ）。p.8 の説明は「購入」を見る旧版である。
  - Event や Project を買うことは獲得ではない。Action フェイズの獲得は数えない。
  - Villa などで Buy フェイズが2回あれば、それぞれで判定する。買ったターンの終わりにも働く。
  - 持ち主が操られるターンの購入は操る人の獲得になるので、持ち主は獲得していないと数える（[alchemy.md](alchemy.md) の Possession の今の規則 8 からの読み）。
- **Fair**（コスト 4、Project、p.8）: 持ち主の各ターンの始めに +1 購入。
- **Fleet**（コスト 5、Project、p.9）: 対局が終わった後、Fleet を持つプレイヤーだけの追加の一巡を行う（必須）。
  - 順は、直前にターンを行った人の次の人から始める。2人とも持てば相手が先、終えた人だけが持てばその人の1回である。
  - 一巡の間に他の追加ターン（Outpost など）が入ってよい。Fleet の最後の追加ターンの後には、どの追加ターンも行わない（p.9）。
  - 得点を数えるのは、全ての Fleet のターンの後である（Fleet を持たない人の分も）。一巡の後で終了条件が解けていても、対局は終わっている（p.9）。
  - 同点の時に比べるターンの数に Fleet のターンは数えない。p.9 はこれを追加ターンと呼び、追加ターンは同点の判定に数えない（Dominion-Alchemy-Rules の PDF 6 ページ目、Alchemy 2021 の PDF 7 ページ目）。
  - 対局を終えたターンに得た他の追加ターンは、後に Fleet のターンが残る時だけ行うと読む（Q-0202）。
  - 最後のターンに Fleet を買っても、終了の時に持っていれば一巡に入る。
  - 1ゲームに1回だけの追加ターンなので、連続3ターンの制限は Fleet のターンに適用しない（2023 年の追加ターンのエラッタのページが制限の対象にしない）。
- **Guildhall**（コスト 5、Project、p.9）: Treasure を獲得した時、+1 Coffers。どう獲得しても、相手のターンでも働く（p.9）。
- **Innovation**（コスト 6、Project、p.9）: 持ち主の各ターンに1度、Action を獲得した時に、それを使ってよい。
  - 1ターンで最初の獲得でなくてもよい。断った後の獲得でも使える。使うと、そのターンはもう使えない（2022 年版エラッタ）。p.9 は最初の獲得だけに使える旧版の説明である。
  - 使うと札は場に出る。場に出せない札（先に別の効果が動かした札）は使えない（p.9）。Action を消費しない。
  - Buy フェイズで獲得した札も使える。+アクションを得ても Action は使えず、引いた Treasure は何も買っていなければ使える（p.9）。
  - 相手のターンの獲得では働かない。持ち主が操られるターンは、獲得が操る人に回るので働かない。
- **Pageant**（コスト 3、Project、p.9）: 持ち主の Buy フェイズの終わりに、残った1コインを払って +1 Coffers を得てよい（任意）。
  - Buy フェイズが1回終わるごとに、払えるのは1コインだけである。Villa などで1ターンに Buy フェイズが2回終われば、そのたびに払える（2022 年版エラッタのページ。C&G 2024 の PDF 7 ページ目の Merchant Guild も、Buy フェイズは何度も終わり得るとする）。p.9 の、ターンに1度という説明は古い。
- **Piazza**（コスト 5、Project、p.9）: 持ち主の各ターンの始めに、山札の一番上を公開し、Action なら使う（必須）。違えば山札の上に戻す（p.9）。
  - 使いは Action を消費しない。Citadel の「最初の Action」になる。山札も捨て札も空なら何もしない。
  - 公開は全員に見える。Patron なら、公開した時に +1 Coffers を得てから使う。
- **Road Network**（コスト 5、Project、p.9）: 他のプレイヤーが Victory の札を獲得するたびに、持ち主は1枚引く（必須）。どう獲得しても、自分のターンでも働く（p.9）。引いた札は持ち主だけが知る。
- **Sewers**（コスト 3、Project、p.9）: 持ち主が、Sewers 以外の方法で札を廃棄するたびに、手札の1枚を廃棄してよい（任意）。
  - どんな廃棄でも働き（Priest、Old Witch、Acting Troupe の自己廃棄、Lurker の Supply の廃棄を含む）、選べるのは手札のどの札でもよい（p.9）。相手のターンの Attack で廃棄した時も働く。
  - Sewers で廃棄した札では Sewers は働かないが、その廃棄の時の効果は働く。
- **Silos**（コスト 4、Project、p.9）: 持ち主の各ターンの始めに、手札の Copper を好きな枚数公開して捨て、捨てた枚数だけ引く。0枚でもよい。先に捨ててから引くので、引く途中のシャッフルには捨てた Copper も入る（p.9）。捨てた枚数と一番上は公開される。
- **Sinister Plot**（コスト 4、Project、p.9）: 持ち主の各ターンの始めに、この Project に自分のトークンを1個置くか、自分のトークンを全部外してその数だけ引くか、どちらかを行う（必須）。
  - トークンはプレイヤーごとに分けて置き、Coffers や Villagers とは別である（p.9）。0個でも外す方を選べる（何も引かない）。数は公開情報。
- **Star Chart**（コスト 3、Project、p.9）: 持ち主がシャッフルするたびに、混ぜる札の中から1枚を選んで一番上に置いてよい（任意）。残りを混ぜる（p.9）。
  - 選ぶ前に、混ぜる札を全部と、これから引く混ぜない山札の残りを見てよい（p.9）。
  - 選んだ札は混ぜた札の一番上で、残っていた山札の札の下に来ると読む。
  - 選ぶ内容は持ち主だけが知る。相手には、1枚を置いたことだけが分かる。
  - どの指示が起こしたシャッフルでも、誰のターンでも働く。Clean-up で手札を引く時のシャッフルも含む。
