# Nocturne のカード（全部）

Nocturne のうち、2人戦の対局に入りうる札の全部について、エンジンがすることを私たちの言葉で書く。王国の札 33 種、Heirloom 7 種、Supply の外の札（Spirit 3 種、Zombie 3 種、Wish、Bat）、Boon 12 枚、Hex 12 枚、State と、それらが動く共通の決まりである。カードの文面は写さない。今のエンジンが動かす札は「エンジンのテスト」の節にある。

## 出典の記号

| 記号 | 出典 |
|---|---|
| NO p.N | `sources/rulebooks/Dominion-Nocturne-Rules.pdf`（2017 年の版）の N ページ目。コインの数はページの画像で読んだ |
| NO2021 p.N | `sources/rulebooks/Nocturne~Rulebook~English~2021.pdf`（2021 年の版）の N ページ目 |
| D2 p.N | `sources/rulebooks/text/Dominion2nd.txt` の N ページ目 |
| AL p.5 | `sources/rulebooks/text/Dominion-Alchemy-Rules.txt` の Possession の項 |
| ME p.3、p.14 | `sources/rulebooks/text/Dominion-Menagerie-Rules.txt` の Way と Way of the Mouse |
| PL p.7、p.8 | `sources/rulebooks/text/DomPlunder.txt` の Cheap の項と Reckless の項 |
| EM p.14 | `sources/rulebooks/text/Dominion-Empires-Rules.txt` の Tomb の項 |
| E2019、E2021、E2022、E2025 | `sources/wiki-jp-crawl/text/` に保存した日本語のドミニオン wiki の、「2019年のルール変更とエラッタ」「錬金術・冒険・帝国・夜想曲・ルネサンスの2021年版について」「海辺・繁栄・異郷2版発表に伴う2022年版エラッタ」「英語版移動動物園（拡張）改版に伴う2025年2月エラッタ」の各ページ |
| W祝福、W呪詛、Wドルイド、W人狼、Wプーカ、W封鎖、W無謀な | `sources/wiki-jp-crawl/text/` に保存した日本語のドミニオン wiki の同じ名前のページ |
| BM詳細、IN屋敷、RC詳細、PO詳細、POトークン | [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号) |

2017 年のルールブックより後の裁定は wiki のページから取る。この文書の札に触れる後の変更は、Necromancer（E2021）、Tracker と Crypt（E2022）、場を離れた Duration と、置いたまま使える札の範囲（E2025）、想定の場所にない札の移動と使用（E2019、E2021）である。2021 年版の文面の書き直しは、Necromancer のほかは、この文書の札の動きを変えない。NO と NO2021 を読み比べても、違いは札の文面だけで、Necromancer の順（NO2021 p.7）のほかに規則の違いはなかった。2026 年 4 月のエラッタ（wiki の「2026年4月エラッタ」のページ）は Treasury と Royal Galley の変更で、この文書の札に触れない。効果のコインの数と獲得の上限は、文字の層に欠けるものがあるので、ページの画像で読んだ。「読み」と書いた所は、出典が直接は書いておらず、出典の決まりから導いたものである。

コストと種別は `data/cards/nocturne/` と同じである。Deluded / Envious の札は、データでは `Envious / Deluded` という名前である。

## 見えるものの前提

- Boon と Hex の山札の順番は、どちらのプレイヤーにも見えない。めくった札は両方に見える。
- Boon と Hex の捨て札は、一番上だけを見てよい（W祝福、W呪詛）。めくりは全部公開なので、覚えているプレイヤーには、捨て札、手元、Druid の脇、山札のどれにどの札があるかが分かる（Q-0012 の回答は覚えておくことを禁じない）。山札の順番は分からない。
- 何枚かを一度に捨てる時は、相手には枚数と、捨て札の一番上になった1枚が見える（Q-0009 の回答）。一番上の決め方はエンジンに任されている。
- Possession のターンに操る人は、操られた人が見るものを見る（AL p.5、Q-0010 の回答）。

## Night フェイズ

- ターンは Action、Buy、Night、Clean-up の順に進む。Night フェイズは Night の札を使うゲームにある（NO p.3）。
- Supply の外の Night の札も、この「Night の札」に入る。Cemetery のある対局は、王国に Night の種類の札がなくても、Haunted Mirror で Ghost を獲得できるので、Night フェイズがある（読み）。
- 手札の Night の札を、何枚でも使える。Action は使わず、使わなくてもよい（NO p.3、W人狼）。
- Night の種類だけを持つ札は、手札から Action フェイズや Buy フェイズに使えない。Werewolf は Action の種類もあるので、どちらのフェイズでも使える（NO p.8）。
- Night に進んだ後は、財宝を出すことも買うこともしない（NO p.3 の順番からの読み）。Debt の返済は、ほかの決定と同じく Night の決定でもできる（Q-0021）。
- Night の札を Night フェイズでない時に使うと、その指示に従う。指示が「Night フェイズなら」と分けている時は、使った時点のターンとフェイズを見る。ターンの始めは Action フェイズに入る（W人狼）。Nocturne でこれに当たるのは Werewolf だけである。
- ほかの札の指示を借りる札は、借りる先が Werewolf でも、手札から Night に使うことはできない。Band of Misfits（BM詳細）と Inheritance の Estate（IN屋敷）がそうである。Overlord も同じである（読み）。
- Night フェイズに Action の札が使われる道筋が1つある（読み。NO p.8、ME p.14、W人狼、Vassal の決まりからの推論で、この組み合わせを書いた出典はない）。Night に使った Werewolf で Way of the Mouse を選び、脇の札が Vassal だと、Vassal が Night フェイズに働き、山札の上の Action の札を使える。それが Throne Room、Werewolf、指示を借りる札、Druid、Pooka のどれでも、使用は Night フェイズの使用で、フェイズを見る指示（Werewolf）は使った時点のフェイズに従う。
- Night に使った札も、Action の札なら Way を選べる（ME p.3、W人狼）。使った後に場にあれば、Royal Carriage を呼べる（W人狼、RC詳細）。Coin of the Realm も呼べる（Adventures のルールブックの 11 ページ目。テスト `coin_of_the_realm_is_called_after_a_werewolf_at_night`）。
- Night の札は Action の種類を持たない限り、Throne Room、Royal Carriage、Way、Band of Misfits が扱えない。扱えるのは Werewolf だけである。
- Night に使う Duration も、ふつうの Duration の決まり（[seaside.md](seaside.md) の「Duration と場に残る期間」「場を離れた Duration」）に従う。
- 見えるもの: フェイズは公開で、使った札も公開である。

## 手札に獲得する札

- Den of Sin、Ghost Town、Guardian、Night Watchman は、獲得すると捨て札でなく手札に入る（NO p.6、p.7）。購入でも、ほかの効果の獲得でも同じである。
- 札自身の決まりが置き換えるのは、既定の行き先である捨て札だけである。獲得させる効果が場所を指定すれば、そこに獲得する。Blockade は脇に獲得し、札は手札に入らない（W封鎖）。手札を指定する Cobbler と Wish が、通常は山札の上に行く札を手札に入れるのと同じ形である（NO p.5、p.10）。山札の上を指定する効果なら、山札の上に入る（読み）。
- 獲得した後に札を動かす効果は、獲得した場所から動かせる。Tracker は、Blockade で脇に獲得した札を山札の上に置ける（W封鎖）。手札に入った札も同じである（読み）。
- Buy フェイズに買えば、そのターンの Night で使える（NO p.6、p.7）。相手のターンに獲得した札は手札に持ったままになる。
- Possession のターンに操られた人が獲得するはずの札は、操る人がその札の通常の獲得先に得る（[alchemy.md](alchemy.md)、[turn-structure.md](../turn-structure.md) の手順 8.1）。これらの札では操る人の手札である（読み）。
- 見えるもの: 獲得した札と、手札に入ることは公開である。

## このターンに獲得した札

- Devil's Workshop と Monastery は、そのターンにこれまで獲得した札の枚数を数える。購入で獲得した札も、ターンの始めの効果で獲得した札も数える。交換で取った札は獲得でないので数えない（NO p.6、p.7）。
- 獲得した後に Changeling と交換した札の獲得は、数に残る（読み。NO p.5 の、獲得で起きることは起きるという決まりから）。
- Possession のターンは、操られた人は何も獲得しないので、数は 0 である（読み。操る人の獲得は AL p.5 による）。
- 枚数は公開の情報である。

## 交換

- 交換は、札を元の山（Supply の山か、Supply の外の山）に戻し、相手の札を山から取って捨て札に置く。獲得ではないので、獲得で起きることは起きない（NO p.4）。
- 両方が交換できる時だけ行う。取る札の山が空なら、何も動かない（NO p.4）。戻す札が指示の時点で想定の場所にない時も、交換しない（読み。E2019 の移動の決まり）。
- 使うのは Changeling、Vampire、Bat である（NO p.4、p.5、p.8、p.9）。
- 見えるもの: 戻した札と取った札は公開である。

## Boon

- 準備: 王国に Fate の札があれば、12 枚の Boon を混ぜて裏向きの山札にし、Will-o'-Wisp の山を Supply の外に置く（NO p.3）。
- Druid があるゲームでは、先に3枚を表向きで Druid の脇に置く。残る9枚が山札で、脇の3枚は、ほかの札の Boon として出ることがない（NO p.3、p.6）。
- Way of the Mouse の脇の札が Fate の札（Druid、Fool、Pixie、Tracker）の時も、Boon の山と Will-o'-Wisp の山を用意する。脇の札が Druid なら、3枚を Druid の脇に置く（ME p.14、NO p.3）。
- 受ける: 山札の一番上を公開し、書かれたことをする。受けるのは強制で、任意なのは各 Boon が任意とする部分だけである（NO p.3、W祝福）。
- 終わった Boon は Boon の捨て札に置く。The Field's Gift、The Forest's Gift、The River's Gift は、受けたプレイヤーの前に置き、そのターンの Clean-up で捨て札に置く（NO p.3）。
- 山札が空の時に受けるなら、先に捨て札を混ぜて山札にする。全部の Boon が捨て札にある時は、いつ混ぜてもよい（NO p.3）。エンジンは必要な時に混ぜる。出る札の確率は変わらない（読み）。
- 混ぜるのは捨て札だけである。前に置いてある札、Druid の脇の札、今解決している札は入らない（W祝福）。
- 決定は受けたプレイヤーがする。複数のプレイヤーが受けるのは Sacred Grove だけで、手番のプレイヤーから順に行う（D2 p.9）。
- 「取る」は、受ける前の状態である。Blessed Village の次のターンへの持ち越しと、Fool の3枚は、取った Boon を前に置き、受けた後で捨て札に置くか前に残す（NO p.5、p.6）。取って持っている Boon は捨て札になく、混ぜ直しに入らない（読み）。
- Pixie は一番上の Boon を捨ててから、受けるかを選ぶ（NO p.7 の札の画像）。
- Boon はゲーム上の「カード」でない。受けることは獲得でなく、場の札にもデッキの札にもならない（NO p.3）。前に置いたままゲームが終わっても、持ち札に数えない（W祝福）。

## Hex

- 準備: 王国に Doom の札があれば、12 枚の Hex を混ぜて裏向きの山札にし、2種類の State の札を用意する（NO p.3）。Way of the Mouse の脇の札が Leprechaun の時も同じである（ME p.14）。
- 受ける: 山札の一番上を公開し、書かれたことをして、Hex の捨て札に置く。前に残る Hex はない（NO p.3）。
- 他のプレイヤー全員が受ける効果は、1枚だけをめくり、全員がその1枚に従う（NO p.3）。守られていて従う人がいなくても、1枚めくる（W呪詛）。
- 山札が空になったら、捨て札を混ぜて山札にする（NO p.3）。エンジンは次に必要になった時に混ぜる。解決の途中で別の Hex がめくられることがある（Locusts が Cursed Village を獲得させる時）。解決中の Hex は捨て札になく、混ぜ直しに入らない（読み）。
- 決定は受けたプレイヤーがする。順番は Boon と同じである。
- Hex もゲーム上の「カード」でない（NO p.3）。
- Attack で Hex を受ける時の Reaction は、Hex をめくる前に公開する（W呪詛、W人狼）。

## State

- State はプレイヤーの前に置く札で、持っている間だけ効く。「カード」でなく、取ることは獲得でない（NO p.3）。
- Deluded / Envious と Miserable / Twice Miserable は両面の札で、プレイヤーごとに1枚持てる（各6枚。NO p.2、p.3、W呪詛）。片方のプレイヤーが持っていても、もう片方も同じ State を持てる。
- ゲーム全体で1枚だけの State は Lost in the Woods である（NO p.2、p.3）。Fool が取る。持っている人は、自分のターンの始めに手札を1枚捨てて Boon を1枚受けてもよい。別のプレイヤーが Fool で取るまで持つ（NO p.6、p.10）。
- 返すとは、誰のものでもない状態に戻すことで、裏返すことではない（W呪詛）。
- 見えるもの: 誰がどの面を持つかは公開である。

## Heirloom

- 王国の札が Heirloom を指定していれば、各プレイヤーは初期デッキの Copper 1枚をその札に替える。使わない Copper は Copper の山に置く（NO p.2）。
- Heirloom を持つ王国の札は Cemetery（Haunted Mirror）、Fool（Lucky Coin）、Pixie（Goat）、Pooka（Cursed Gold）、Secret Cave（Magic Lamp）、Shepherd（Pasture）、Tracker（Pouch）の 7 種である（NO p.5〜p.8）。複数あれば、それぞれに Copper 1枚を替える（NO p.2）。
- 2人戦の初期デッキは Estate 3、Copper（7 − Heirloom の数）、Heirloom 各1枚で、Copper の山は 60 − 2 × (7 − Heirloom の数) 枚になる。Heirloom が1種なら 48 枚である（D2 p.2 の枚数と NO p.2 からの計算）。
- Heirloom は Supply にないので、買えず、Supply からの獲得の対象にならない。山がないので、廃棄置き場から獲得することはできても、戻す先がない（読み）。
- Way of the Mouse の脇の札が Heirloom を持つ時（Pixie、Tracker、Fool）にも Heirloom を配る（読み。Q-0110）。
- 見えるもの: 各プレイヤーの初期デッキの内訳は公開である。引いた札は持ち主だけが見る。

## Spirit と Supply の外の札

- Will-o'-Wisp、Imp、Ghost は Spirit で、Supply の外の山にある（NO p.3、p.6）。ほかに Supply の外にあるのは Wish、Bat の山と、廃棄置き場に置く Zombie 3 枚である。
- 枚数は Will-o'-Wisp 12、Imp 13、Ghost 6、Wish 12、Bat 10、Zombie 各1（NO p.2）。Supply の外の山は、空になってもゲームの終了条件に数えない（D2 p.6 は Supply の山を数える）。
- 買えず、Supply から獲得する効果の対象にならない（コストの後の * は、買えない印）。獲得させる効果があれば獲得し、獲得は獲得として扱う（獲得の時点の効果が働き、数に入る）。
- 山を用意する条件（NO p.3）: Fate の札があれば Will-o'-Wisp。Exorcist があれば3つの Spirit の山すべて。Devil's Workshop か Tormentor があれば Imp。Cemetery があれば Ghost。Vampire があれば Bat。Leprechaun か Secret Cave があれば Wish。Necromancer があれば Zombie 3 枚を廃棄置き場に置く。
- Way of the Mouse の脇の札が必要とする山も用意する（ME p.14）。Fool、Pixie、Tracker、Druid は Will-o'-Wisp、Leprechaun は Wish である。
- Possession のターンの獲得は操る人のものになる（AL p.5）。
- 見えるもの: 山の残りと、出し入れした札は公開である。

## 王国の札

33 種の王国の山はふつう 10 枚で、勝利点の Cemetery だけは2人戦で 8 枚である（D2 p.3）。コストと種別は `data/cards/nocturne/` と同じである。

### Bard（コスト 4、Action-Fate、NO p.5）

- +2 コインを得てから、Boon を1枚受ける。受けるのは強制である。
- 見えるもの: めくった Boon は公開である。

### Blessed Village（コスト 4、Action-Fate、NO p.5）

- +1 Card、+2 アクション。
- 獲得した時、Boon を1枚取る。札を見てから、今受けるか、自分の次のターンの始めに受けるかを選ぶ。取るのと、どちらかで受けるのは強制で、任意なのは時期だけである。
- 持ち越した Boon は、受けるまで自分の前に置く。前に残す種類の Boon は、受けたターンの Clean-up まで残る。
- 相手のターンに獲得した時も、「次のターン」は自分の次のターンである。
- 持ち越した Boon は、他のターンの始めの効果と順を選べる。
- Possession のターンの獲得は操る人の獲得なので、操る人が取る（読み。AL p.5）。
- 見えるもの: 取った Boon は公開で、持ち越しているかも分かる。

### Cemetery（コスト 4、Victory、Heirloom は Haunted Mirror、NO p.5）

- 得点は 2 点。
- 獲得した時、手札を 0 枚から 4 枚まで廃棄してよい。まとめて選んで同時に廃棄する（読み。[dominion.md](dominion.md) の Chapel と同じ形）。廃棄で起きることは、全部を廃棄した後で順を選んで解決する（Dominion-Rules-DarkAges の p.3、p.6）。手札が少なければ、ある分までである。
- 廃棄で起きること（Haunted Mirror など）は、廃棄したプレイヤーが解決する。
- 見えるもの: 廃棄した札は公開である。

### Changeling（コスト 3、Night、NO p.5）

- Night に使うと、Changeling を廃棄し、自分の場にある札1枚の写しを獲得する。場のどの札も選べ、財宝や、前のターンから残る Duration も含む（NO p.5）。場に札がなければ何も獲得しない。
- 写しは Supply の山から獲得する。山のない札（Heirloom）や、空の山の札を選ぶと、何も得ない。Spirit、Bat、Wish のような Supply の外の札を選んでも何も得ない（読み。Q-0111）。
- Changeling の山が Supply にある対局で、この山が空でない間は、コストが 3 コイン以上の札を獲得するたびに、その札を Changeling と交換してよい。自分のターンでも相手のターンでも、両方のプレイヤーに働く。任意である（NO p.5）。
- 条件は、獲得した札を元の山に戻せることと、Changeling の山に札があること。コインの部分が 3 未満の札は、値下げでそうなった時も交換できない。Potion か Debt だけでコインが 0 の札（Transmute など）もできない（NO p.5）。コインが 3 以上なら、Potion や Debt が付いていてもできる（読み。比べ方は Q-0008）。
- 交換した Changeling は、獲得した札がどこへ行ったかによらず、捨て札に置く（NO p.5）。獲得した札で起きることは起きる（NO p.5）。
- 同じ獲得で働くほかの効果との順は、獲得した人が選ぶ。先に獲得した札を動かした後の扱いは Q-0112 の読みに従う。
- Blockade で脇に獲得した札も交換できる。この時も、交換した Changeling は捨て札に置く（W封鎖）。
- 見えるもの: 交換の有無、戻した札、取った Changeling は公開である。

### Cobbler（コスト 5、Night-Duration、NO p.5）

- 次の自分のターンの始めに、コストが 4 コイン以下の札を1枚、手札に獲得する。強制で、対象がなければ何もしない。「4 コイン以下」に Potion と Debt を含むコストは入らない（Q-0008 の比べ方）。
- 通常は山札の上などに行く札も、手札に入る（NO p.5）。
- 手札に来た札は、そのターンに使える。Night の札なら、同じターンの Night で使える。
- この獲得は、そのターンに獲得した枚数に入る。
- 次のターンの Clean-up まで場に残る。
- 見えるもの: 獲得した札は公開である。

### Conclave（コスト 4、Action、NO p.5）

- +2 コインを得る。その後、手札の Action の札を1枚使ってもよい。ただし、同じ名前の札が自分の場にあるものは使えない。使ったら、その解決が終わった後に +1 アクションを得る。
- この使用はアクションを使わない。同じ名前かは、使う時点の場で決まる。前のターンから残る Duration も場の札で、廃棄などで場を離れた札の名前は妨げない（NO p.5）。
- 使えるのは任意なので、使える札がなくても +2 コインだけは得る。
- Conclave 自身は場にあるので、ふつうは別の Conclave を使えない。Throne Room で2回使うと、1回目で使った札が場にあれば、2回目は同じ名前を使えない。
- Conclave で使った Action は、場に残っていれば Royal Carriage を呼べる（E2021 の Royal Carriage の文面）。Conclave で手札の Throne Room を使うこともできる。Throne Room は手札の札を使うので、Conclave がすでに使った札を使い直すことはできない。Band of Misfits、Overlord、Inheritance で置いたまま使うと、Conclave は場に出ないので、場に同じ名前があるかは実際の場の札で決まる。
- 見えるもの: 使った札は公開である。使わない時、手札は見せない。

### Crypt（コスト 5、Night-Duration、NO p.5、E2022）

- 自分の場にある、Duration でない財宝を好きな枚数（0 枚でもよい）、この Crypt の下に伏せて脇に置く。今の文面では Duration の財宝は置けない（E2022）。
- 同じ名前の財宝が場に複数ある時は、場に残らない札から置く（仮定、[Q-0351](../open-questions.md)）。
- 脇に札がある間、自分の各ターンの始めに、1枚を手札に加える。強制で、どれを手札に加えるかは持ち主が選ぶ。
- 最後の1枚を加えたターンの Clean-up で Crypt を捨てる。何も置かなければ、使ったターンの Clean-up で捨てる。
- 脇に置く財宝のコインは、そのターンの分として残る。脇の札は手札でも場でもないが、持ち主の札として終了時に数える。
- Crypt がターンの終わりに場にないと、脇の札はその後手札に戻らず、脇に残る（読み。E2025 の場を離れた Duration の決まり）。
- 見えるもの: 持ち主はいつでも見られ、相手は見られない（NO p.5）。脇に置く枚数と残りの枚数は公開である。どの札が場を離れたかは公開で、どれが手札に戻ったかは持ち主だけが知る（読み。Q-0114）。

### Cursed Village（コスト 5、Action-Doom、NO p.6）

- +2 アクションの後、手札が 6 枚になるまで引く。6 枚以上なら引かない。山札と捨て札を合わせて足りなければ、引ける分だけ引く。
- 獲得した時、Hex を1枚受ける。強制である。Attack でないので、Moat は働かない。
- 獲得は Buy フェイズが多いので、何も起きない Hex もある（NO p.6）。
- Possession のターンの獲得は操る人の獲得なので、Hex は操る人が受ける（読み。AL p.5）。
- 見えるもの: 引いた札は持ち主だけが見る。Hex は公開である。

### Den of Sin（コスト 5、Night-Duration、NO p.6）

- 次の自分のターンの始めに 2 枚引く。強制である。
- 獲得すると手札に入る（「手札に獲得する札」の節）。
- 次のターンの Clean-up まで場に残る。
- 見えるもの: 使ったことは公開で、引いた札は持ち主だけが見る。

### Devil's Workshop（コスト 4、Night、NO p.6）

- 使う時点で、そのターンに獲得した札の枚数により、次の1つをする。0 枚なら Gold を獲得する。1 枚なら 4 コイン以下の札を1枚獲得する。2 枚以上なら Imp を1枚、Imp の山から獲得する（NO p.6、p.6 の札の画像）。
- どれになるかは枚数で決まり、選べない。獲得は強制で、対象の山が空なら何も得ない。代わりの獲得はない。
- 枚数の数え方は「このターンに獲得した札」の節にある。これ自身の獲得は、後の Devil's Workshop の数に入る。
- 見えるもの: 獲得した札は公開である。

### Druid（コスト 2、Action-Fate、NO p.6）

- +1 Buy の後、脇の3枚の Boon から1枚を選んで受ける。選ぶのは強制である（NO p.6、Wドルイド）。
- 選んだ Boon は Druid の脇から動かない。前に置く種類の Boon も同じである（NO p.6、Wドルイド）。+1 Action やコインはその場で得る。The River's Gift を選んだ時の引く効果は、札が動かなくてもターンの終わりに起きる（NO p.3、p.6、p.11 からの読み）。
- 受けるたびに指示に従う。Throne Room で The River's Gift を2回選べば、ターンの終わりに2枚引く（読み）。Field と Forest も2回分を得る。
- Boon の捨て札と山札は変わらない。
- 見えるもの: 脇の3枚は準備から公開で、どれを選んだかも公開である。

### Exorcist（コスト 4、Night、NO p.6）

- 手札の札を1枚廃棄し、廃棄した札より安い Spirit を、Spirit の山のどれかから1枚獲得する。廃棄も獲得も強制である。手札がなければ何もしない。
- 「より安い」は今のコストで比べる。Will-o'-Wisp 0、Imp 2、Ghost 4 が基本で、値下げは Spirit にも効く。Potion と Debt は Q-0008 の比べ方に従う。Potion も Debt もない 0 コインの札を廃棄すると、獲得できる Spirit はない。
- 廃棄で起きることを解決してから獲得する。候補の山がすべて空なら何も得ない。
- Silver を廃棄すれば、Will-o'-Wisp か Imp を獲得できる（NO p.6）。
- 見えるもの: 廃棄した札と獲得した札は公開である。

### Faithful Hound（コスト 2、Action-Reaction、NO p.6）

- 使うと 2 枚引く。
- Clean-up 以外でこの札を捨てた時、脇に置いてもよい。置けば、そのターンの終わり（次の手札を引いた後）に手札に加える。任意である。
- 手札からでなく、山札から捨てられた時も働く（Night Watchman など）。自分のターンでも相手のターンでも働く。
- Vassal が山札から捨てた Hound は、脇に置くと Vassal は使えない。脇に置かなければ、捨て札から使える（E2021）。
- 「捨てる」でない移動で捨て札に入った時は働かない。獲得した時と、山札を捨て札に置く時がそうである（NO p.6）。Bad Omens の山札の移動もこれに当たる（NO p.6、Dominion-Rules-DarkAges の p.10）。
- 何枚かを同時に捨てた中にあれば、それぞれの Hound で選べる。捨て札の一番上にない時も脇に置ける（読み。E2019 の捨て札から動かす扱い）。
- 相手のターンに捨てた Hound は、そのターンの終わりに手札に加わり、次の自分のターンに持ち越す。
- The River's Gift の引く効果とは、同じターンの終わりに働き、順は持ち主が選ぶ（読み。NO p.11）。
- 脇の札は持ち主の札として終了時に数える。
- 見えるもの: 捨てた札と、脇に置いたかは公開である。

### Fool（コスト 3、Action-Fate、Heirloom は Lucky Coin、NO p.6）

- Lost in the Woods を持っていなければ、取る。相手が持っていれば、相手から移る。続けて Boon を3枚取り、好きな順で受ける。持っていれば、何もしない。
- 受ける順は1枚ずつ、前の1枚を解決してから次を選ぶ。全部の順を先に決めなくてよい（NO p.6）。3枚とも受けるのは強制である。
- 残りを持っている間の Boon は、捨て札にも山札にもない。受けた後で、前に残す種類は前に置き、ほかは捨て札に置く。
- 山札と捨て札を合わせて 3 枚未満なら、取れる分だけ取る（読み）。
- 見えるもの: 取った3枚、受ける順、State の持ち主は公開である。

### Ghost Town（コスト 3、Night-Duration、NO p.6）

- 次の自分のターンの始めに、1 枚引き、+1 アクション。強制である。
- 獲得すると手札に入る（「手札に獲得する札」の節）。
- 次のターンの Clean-up まで場に残る。
- 見えるもの: 使ったことは公開で、引いた札は持ち主だけが見る。

### Guardian（コスト 2、Night-Duration、NO p.7）

- 次の自分のターンまで、相手が使う Attack の札は、このプレイヤーに効かない。次の自分のターンの始めに +1 コイン。どちらも任意でない。自分で受けたい効果でも、効かなくなる（NO p.7）。
- 獲得すると手札に入る（「手札に獲得する札」の節）。
- 守られるのは、Guardian を使った後に使われた Attack である。Attack の影響を受けるかは、使った時に決まる（[seaside.md](seaside.md) の Lighthouse と同じ扱い、読み）。
- Reaction の公開は妨げない（NO p.7）。Attack でない原因の Hex や Boon は防げない。
- 次のターンの Clean-up まで場に残る。Guardian が場を離れてターンの終わりを迎えると、効果はその後続かない（E2025）。
- 見えるもの: 使ったことは公開である。

### Idol（コスト 5、Treasure-Attack-Fate、NO p.7）

- 2 コインを得る。使った後、自分の場の Idol の枚数が奇数なら Boon を1枚受け、偶数なら相手が Curse を1枚獲得する。受けるのも獲得も強制である。
- 数えるのは、そのターンに使った枚数でなく、今の場にある枚数である（NO p.7）。今の使用の札も数える。
- Curse の山が空なら、相手は何も得ない。
- 使うたびに Attack の使用で、Moat の公開の時点がある。奇数の回でも公開できる（読み）。Moat と Guardian は Curse を防ぐ。Boon には影響しない。
- Throne Room と Royal Carriage は財宝を扱わないので使えない。Reckless の山なら指示に2回従い、場の枚数は同じなので、同じ側を2回する。
- 財宝をまとめて出す選択肢は、この札を含めない（決定と Attack があるので、読み）。
- 見えるもの: 出した札、めくった Boon、獲得した Curse は公開である。

### Leprechaun（コスト 3、Action-Doom、NO p.7）

- Gold を1枚獲得する。その後、自分の場の札がちょうど 7 枚なら、Wish を1枚獲得し、そうでなければ Hex を1枚受ける。どちらも強制である。
- 場の枚数には、この Leprechaun 自身、このターンに使った札、前のターンから残る Duration が入り、場を離れた札は入らない（NO p.7）。
- Gold の山が空なら Gold を得ないだけで、続ける。7 枚で Wish の山が空なら、何も起きない（Hex は受けない）。
- 置いたまま使われた時は、Leprechaun は場になく、使う札（Overlord など）が場にある（読み）。
- Hex は Attack でないので、Moat は働かない。
- 見えるもの: 獲得した札と Hex は公開である。

### Monastery（コスト 2、Night、NO p.7）

- そのターンに獲得した札の枚数まで、手札の札か、場の Copper を廃棄してよい。どれを何枚ずつ廃棄するかは自由で、各回は任意である。
- まとめて選んで同時に廃棄する（読み。[dominion.md](dominion.md) の Chapel と同じ形）。廃棄で起きることは、全部を廃棄した後で順を選んで解決する（Dominion-Rules-DarkAges の p.3、p.6）。
- 場の Copper を廃棄しても、すでに得たコインは残る。
- 獲得が 0 枚なら何もしない。数え方は「このターンに獲得した札」の節にある。
- 見えるもの: 廃棄した札は公開である。

### Necromancer（コスト 4、Action、NO p.7）

- 準備: Zombie Apprentice、Zombie Mason、Zombie Spy を廃棄置き場に置く（NO p.3）。
- 廃棄置き場の、表向きで Duration でない Action の札を1枚選び、そのターンの間だけ裏向きにしてから、廃棄置き場に置いたまま使う（NO2021 p.7、E2021）。ターンの終わりに表に戻す。選べる札があれば強制である。
- 使うのは札の個体ごとで、同じ名前が2枚あれば1枚ずつ使える。表向きの札がなければ何もしない。
- 使った札は場にない。自分を動かす指示は失敗する。動かしたことを確かめる指示（Pixie）は働かず、確かめない指示（Tragic Hero の獲得）は働く。「場にある間」の効果は働かない（NO p.7）。
- 別の Necromancer を使えるが、ふつうは役に立たない（NO p.7）。選んだ札は使う前に裏向きになるので、自分を使い続けることはできない（E2021）。
- Way は選べる（読み）。Way が札を動かす時は失敗する。
- Werewolf を廃棄置き場から使うと、Action フェイズの使用なので +3 Cards になる（読み）。
- Band of Misfits、Overlord、Inheritance で Necromancer を置いたまま使える（今の種別は Command でない）。
- Possession のターンに、操られた人が廃棄した札は脇に置かれ、廃棄置き場にないので使えない（読み。AL p.5）。
- Lurker や Graverobber などが廃棄置き場の Zombie を獲得すると、ふつうの Action の札としてデッキに入る（読み）。
- 見えるもの: 廃棄置き場の札と向きは公開で、選んだ札は両方が知る。

### Night Watchman（コスト 3、Night、NO p.7）

- 自分の山札の上 5 枚を見て、好きな数を捨て、残りを好きな順で戻す。任意なのは捨てる数と順で、0 枚でもよい。
- 山札が足りなければ先に混ぜる（D2 p.8）。合わせて 5 枚に足りなければ、ある分だけ見る。
- 捨てる札は同時に捨てる。捨てた Faithful Hound は脇に置ける。
- 獲得すると手札に入る（「手札に獲得する札」の節）。
- 見えるもの: 見た札と戻した順は持ち主だけ。捨てた枚数と捨て札の一番上は公開。

### Pixie（コスト 2、Action-Fate、Heirloom は Goat、NO p.7）

- +1 Card、+1 アクション。Boon の山札の一番上をめくって捨てる。Pixie を廃棄してもよく、廃棄した時は、その Boon を2回受ける。廃棄しなければ、何も受けない。
- 前に残す種類の Boon は、前に移して、2回分を覚えておく（NO p.7）。
- 廃棄できなかった時（Necromancer で廃棄置き場から使った時、置いたまま使った時、Throne Room の2回目で既に廃棄した時）は、受けない（NO p.7 の Necromancer の扱い、ほかは読み）。
- 2回の受け取りは独立で、それぞれの任意の部分を選び直す。The River's Gift なら 2 枚引き、The Sky's Gift は2回捨てられる（読み）。
- Way を選ぶと、Boon はめくらない。
- 見えるもの: めくった Boon と廃棄は公開である。

### Pooka（コスト 5、Action、Heirloom は Cursed Gold、NO p.7）

- 手札の財宝1枚を廃棄してもよい。Cursed Gold は選べない。廃棄した時は 4 枚引く。廃棄しなければ何も引かない（NO p.7、Wプーカ）。
- 財宝の種類を持てば、ほかの種類があっても選べる。
- 廃棄で起きることは、引く前に解決する（Wプーカ）。
- 見えるもの: 廃棄した札は公開、引いた札は持ち主だけが見る。廃棄しない時、手札は見せない。

### Raider（コスト 6、Night-Duration-Attack、NO p.7）

- 相手は、手札が 5 枚以上なら、使ったプレイヤーの場にある札と同じ名前の札を1枚選んで捨てる。該当がなければ手札を公開して示す。強制で、どれを捨てるかは相手が選ぶ。4 枚以下なら何もしない。
- 「場にある札」には Raider 自身、そのターンの財宝、前のターンから残る Duration が入る（NO p.7）。名前は使った時点の場で見る。
- 次の自分のターンの始めに +3 コイン。強制で、次のターンの Clean-up まで場に残る。
- Attack の使用なので、Reaction の公開と、Guardian などの防御がある。守られた相手は捨てない。
- 捨てた Faithful Hound は脇に置ける（NO p.6）。
- 見えるもの: 捨てた札、または公開した手札は両方が見る。

### Sacred Grove（コスト 5、Action-Fate、NO p.8）

- +1 Buy、+3 コイン、Boon を1枚受ける（強制）。その Boon が +1 コインを与えない種類なら、相手も同じ Boon を受けてよい（任意）。
- +1 コインを与えるのは The Field's Gift と The Forest's Gift で、この2枚は共有しない（NO p.8）。
- 受ける順は、使ったプレイヤー、次に相手。それぞれが自分の手札と山札で解決する。
- The River's Gift は、受けた相手も使ったプレイヤーのターンの終わりに 1 枚引く（NO p.8）。
- Boon の札は1枚で、全員が解決した後で、使ったプレイヤーの決まりに従って捨て札か前に置く（読み）。
- 相手が受ける Boon は Attack でないので、Moat は働かない。
- 見えるもの: 相手が受けるかどうかは公開で、引いた札は持ち主だけが見る。

### Secret Cave（コスト 3、Action-Duration、Heirloom は Magic Lamp、NO p.8）

- +1 Card、+1 アクションの後、手札を 3 枚捨ててもよい。3 枚捨てたら、次の自分のターンの始めに +3 コインを得る。
- 手札が 3 枚未満でも捨てることを選べる。その時は全部を捨て、+3 コインはない（NO p.8）。
- 3 枚捨てた時だけ、次のターンの Clean-up まで場に残る。捨てなかった時と、足りなかった時は、使ったターンの Clean-up で捨てる（NO p.8）。
- Duration なので、Band of Misfits、Overlord、Inheritance は選べず、Way of the Mouse の脇の札にもできない（E2025）。Throne Room と Royal Carriage は扱える。
- 見えるもの: 捨てた枚数と一番上は公開。残りの手札は見せない。

### Shepherd（コスト 4、Action、Heirloom は Pasture、NO p.8）

- +1 アクションの後、手札の勝利点の種別を持つ札を好きな枚数捨て、捨てた 1 枚につき 2 枚引く。0 枚でもよい。
- 捨てる札は公開し、同時に捨ててから引く。勝利点の種別があれば、ほかの種別があっても捨てられる。
- 引ける札が足りなければ、ある分だけ引く。
- 見えるもの: 捨てた札は公開、引いた札は持ち主だけが見る。

### Skulk（コスト 4、Action-Attack-Doom、NO p.8）

- +1 Buy の後、相手が次の Hex を受ける。
- 獲得した時、Gold を1枚獲得する。強制で、購入でもほかの獲得でも働く（NO p.8）。Gold の山が空なら何もない。
- Changeling と交換しても、Gold の獲得は起きる（NO p.5）。
- Attack の使用なので、Reaction の公開は Hex より前である。誰も従わなくても Hex は 1 枚めくる。
- 見えるもの: 獲得した札とめくった Hex は公開である。

### Tormentor（コスト 5、Action-Attack-Doom、NO p.8）

- +2 コイン。自分の場にほかの札がなければ、Imp を1枚、Imp の山から獲得する。そうでなければ、相手が次の Hex を受ける。どちらになるかは場で決まり、選べない。
- 「ほかの札」は、この Tormentor 以外の場の札である。前のターンから残る Duration は場の札で、場を離れた札は数えない（NO p.8）。Throne Room で使うと Throne Room が場にあるので、2回とも Hex になる。
- 置いたまま使う時は、使う札（Overlord など）が場にあるので Hex になる（読み）。
- Imp の山が空なら、Imp の枝では何もしない。
- Attack の使用なので、どちらの枝でも Reaction の公開の時点がある（読み）。
- 見えるもの: 獲得した札とめくった Hex は公開である。

### Tracker（コスト 2、Action-Fate、Heirloom は Pouch、NO p.8、E2022）

- +1 コインと、Boon を1枚受ける（強制）。そのターンに札を獲得する時、山札の上に置いてもよい。何枚獲得しても、1枚ごとに選べる（NO p.8）。
- 今の文面は「このターン」の効果なので、Tracker が場を離れても、ターンの間は続く（E2022）。2017 年の版は「場にある間」である。
- Boon で獲得する札（The Mountain's Gift の Silver など）も、山札の上に置ける（NO p.8。今の文面での順は Q-0113）。
- 同じ獲得で働くほかの効果との順は、持ち主が選ぶ。
- 置いたまま使った時も、このターンの効果は働く（読み。NO p.7 の「場にある間」の扱いは、今の文面では当たらない）。
- 見えるもの: 山札の上に置いたことは公開である。

### Tragic Hero（コスト 5、Action、NO p.8）

- +3 Cards、+1 Buy の後、手札が 8 枚以上なら、Tragic Hero を廃棄して財宝を1枚獲得する。どちらも強制である。
- 廃棄できない時（Throne Room の2回目で既に廃棄した時、置いたまま使った時、廃棄置き場から使った時）も、財宝は獲得する（NO p.7、p.8）。
- 財宝は Supply の財宝から選ぶ。コストの上限はない。
- 見えるもの: 廃棄と獲得した札は公開である。引いた札は持ち主だけが見る。

### Vampire（コスト 5、Night-Attack-Doom、NO p.8）

- 順に行う。相手が次の Hex を受ける。コストが 5 コイン以下の、Vampire でない札を1枚獲得する（強制、対象がなければ何もしない）。この Vampire を Bat と交換する。
- Bat の山が空なら交換せず、ほかは行う（NO p.8）。交換した Bat は捨て札に置く（NO p.8）。
- 「5 コイン以下」に Potion と Debt を含むコストは入らない（Q-0008）。
- Attack の使用なので、Reaction の公開は Hex より前である。Moat があれば Hex に従わないが、獲得と交換は行う。
- 見えるもの: Hex、獲得した札、交換は公開である。

### Werewolf（コスト 5、Action-Night-Attack-Doom、NO p.8）

- 自分の Night フェイズに使うと、相手が次の Hex を受ける。それ以外で使うと +3 Cards（NO p.8）。
- Action フェイズの使用は Action を1つ使う。Night の使用は使わない。
- どちらのフェイズでも Attack の使用なので、使った時に Reaction の時点がある。引く前、Hex をめくる前である（W人狼）。
- 見えるもの: 使った札とフェイズ、めくった Hex は公開である。引いた札は持ち主だけが見る。

## Heirloom の札

Heirloom は、王国の札に指定がある時だけ初期デッキに入る。どれも財宝で Supply の外にある。出すのは任意で、出した後の指示は、「してよい」と書いた所のほかは強制である。財宝をまとめて出す選択肢は、獲得や決定を伴う札を含めない（読み。Q-0006）。

### Cursed Gold（コスト 4、Treasure-Heirloom、NO p.9）

- 3 コインを得て、Curse を1枚獲得する（NO p.9 の画像）。
- 出さないこともでき、その時は Curse を獲得しない（NO p.9）。財宝をまとめて出す選択肢は、この札を含めない（読み）。
- 出したら獲得は強制である。Curse の山が空なら、コインだけを得る。
- Envious は Silver と Gold の決まりなので、この札の 3 コインは変わらない（NO p.10）。
- 見えるもの: 出した札と獲得した Curse は公開である。

### Goat（コスト 2、Treasure-Heirloom、NO p.9）

- Pixie の Heirloom。+1 コインを得て、手札の1枚を廃棄してもよい（NO p.9）。
- 廃棄で起きることは、廃棄したプレイヤーが解決する。
- 見えるもの: 廃棄した札は公開である。

### Haunted Mirror（コスト 0、Treasure-Heirloom、NO p.9）

- Cemetery の Heirloom。出すと +1 コインだけ。
- この札を廃棄した時、手札の Action の札を1枚捨ててもよく、捨てたら Ghost を1枚獲得する。廃棄の方法はこの札にはなく、ほかの効果による（NO p.9）。どの場所から廃棄しても働く。
- 捨てる札がなければ何も起きない。Ghost の山が空なら、捨てても獲得はない（読み）。
- 見えるもの: 捨てた札と獲得した札は公開である。

### Lucky Coin（コスト 4、Treasure-Heirloom、NO p.9）

- Fool の Heirloom。出すと +1 コインと、Silver を1枚獲得する。出すのは任意で、出したら獲得は強制である（NO p.9）。
- Envious はこの札の 1 コインを変えない。獲得した Silver を後で出せば、Envious の決まりが効く（NO p.10）。
- Silver の山が空なら、コインだけを得る。
- 見えるもの: 出した札と獲得した札は公開である。

### Magic Lamp（コスト 0、Treasure-Heirloom、NO p.9）

- Secret Cave の Heirloom。出すと +1 コイン。その時、場の札のうち、同じ名前がちょうど1枚しかないものが 6 種類以上あれば、この札を廃棄し、廃棄した時は Wish を 3 枚獲得する。どちらも強制である。
- この札も 1 種類に数え、前のターンから残る Duration も数える。2 枚以上ある名前は数えない（NO p.9）。
- 廃棄の後もコインは残り、続けて財宝を出せる（NO p.9）。
- Wish が 3 枚に足りなければ、ある分だけ獲得する。廃棄できない時は、Wish を得ない。
- 見えるもの: 廃棄と獲得は公開である。

### Pasture（コスト 2、Treasure-Victory-Heirloom、NO p.9）

- Shepherd の Heirloom。出すと +1 コイン。ゲーム終了の得点では、持っている Estate 1 枚につき 1 点である（NO p.9 の例）。
- 勝利点の種別を持つので、Shepherd で捨てられる。
- 見えるもの: 出した札は公開である。

### Pouch（コスト 2、Treasure-Heirloom、NO p.9）

- Tracker の Heirloom。出すと +1 コインと +1 Buy。ほかの効果はない。
- 見えるもの: 出した札は公開である。

## Supply の外の札

山と準備は「Spirit と Supply の外の札」の節にある。

### Will-o'-Wisp（コスト 0*、Action-Spirit、NO p.9）

- +1 Card と +1 Action の後、山札の一番上を公開する。コストが 2 コイン以下なら手札に入れ、そうでなければ山札の上に残す（NO p.9）。
- Potion か Debt を含むコストは、2 コイン以下でない（NO p.9）。コストは公開した時点の値で、値下げが効く（読み）。
- 山札も捨て札も空なら、公開する札がなく、何も起きない。
- 見えるもの: +1 Card で引いた札は持ち主だけが見る。公開した札は両方が見る。山札に残れば、両方が一番上を知る。

### Imp（コスト 2*、Action-Spirit、NO p.9）

- 2 枚引き、その後で、同じ名前の札が自分の場にない Action の札を、手札から1枚使ってもよい。任意である。
- 名前の判定は Conclave と同じで、廃棄などで場を離れた札の名前は妨げない（NO p.9）。
- Imp 自身が場にあるので、ふつうは Imp を使えない（NO p.9）。
- この使用はアクションを使わない。+1 アクションはない。
- 獲得させるのは Devil's Workshop、Tormentor、Exorcist である。
- 見えるもの: 使った札は公開、引いた札は持ち主だけが見る。

### Ghost（コスト 4*、Night-Duration-Spirit、NO p.9）

- 使うと、Action の札が出るまで山札を公開し、ほかの札を捨てて、その Action を脇に置く。次の自分のターンの始めに、その札を2回使う。どれも強制である（NO p.9）。
- 山札が尽きたら、公開した札を除いた捨て札を混ぜて続ける。それでも Action がなければ、公開した札を全部捨て、何もしない。Ghost はそのターンの Clean-up で捨てる（NO p.9）。
- 2回の使用は、間にほかのターンの始めの効果を挟まず、1回目を解決し終えてから2回目を行う。アクションは使わない（NO p.9）。
- 脇の札が自分を廃棄しても、2回目を行う（NO p.9）。Duration なら、Ghost もその札と一緒に残る（NO p.9）。
- Action でも Night でもある Werewolf は脇に置け、ターンの始めに使うので +3 Cards になる（読み）。
- 脇に置く札は持ち主の札として数える。
- 見えるもの: 公開した札、脇に置いた札、使うことは公開である。

### Wish（コスト 0*、Action、NO p.10）

- +1 アクションの後、この札を Wish の山に戻す。戻せた時は、コストが 6 コイン以下の札を1枚、手札に獲得する（強制、対象がなければ何もしない）。
- 戻せなければ獲得しない（NO p.10）。Throne Room の2回目は戻せないので +1 アクションだけである（読み）。
- 本来ほかの場所に行く札も、手札に入る（NO p.10）。
- 「6 コイン以下」に Potion と Debt を含むコストは入らない（Q-0008）。
- 見えるもの: 戻したことと獲得した札は公開である。

### Bat（コスト 2*、Night、NO p.9）

- 手札の札を 0 枚から 2 枚廃棄してよい。1 枚以上廃棄したら、この Bat を Vampire と交換する。
- Vampire の山が空なら、交換はできず、廃棄は行う（NO p.9）。
- Vampire は捨て札に置く（NO p.9）。
- 廃棄は同時に行う（読み）。廃棄で起きることは、全部を廃棄した後で順を選んで解決する（Dominion-Rules-DarkAges の p.3、p.6）。廃棄の能力は廃棄の直後に起きるので（同 p.3）、交換はその解決の後である。
- 見えるもの: 廃棄した札と交換は公開である。

### Zombie Apprentice（コスト 3、Action-Zombie、NO p.10）

- 手札の Action の札を1枚廃棄してもよい。廃棄したら、3 枚引き、+1 アクション。
- Necromancer で廃棄置き場に置いたまま使う。Zombie 自身は廃棄置き場から動かない。
- 見えるもの: 廃棄した札は公開、引いた札は持ち主だけが見る。

### Zombie Mason（コスト 3、Action-Zombie、NO p.10）

- 自分の山札の一番上を廃棄し、廃棄した札より 1 コイン高いコストまでの札を、1枚獲得してもよい。廃棄は強制で、獲得は任意である（NO p.10）。
- 廃棄した札と同じ名前の札など、それ以下のコストも獲得できる（NO p.10）。Potion と Debt は、廃棄した札の分まで許す（Q-0008 の比べ方による読み）。
- 山札と捨て札が空なら、何も廃棄せず、獲得もない。
- 見えるもの: 廃棄した札と獲得した札は公開である。

### Zombie Spy（コスト 3、Action-Zombie、NO p.10）

- +1 Card、+1 アクションの後、山札の一番上を見て、捨てるか戻すかを選ぶ（NO p.10）。
- 山札と捨て札が空なら、見る札はない。
- 見えるもの: 見た札は持ち主だけで、捨てた札は公開である。

## Boon 12 枚

出典は NO p.11 の札の画像と注、数は W祝福でも確かめた。「前に置く」は Clean-up まで持つ札である。

| Boon | 頁 | すること | 前に置く | 見えるもの |
|---|---|---|---|---|
| The Earth's Gift | NO p.11 | 手札の財宝1枚を捨ててもよい。捨てたら、コスト 4 以下の Supply の札を1枚獲得する（対象があれば必ず） | | 捨てた札と獲得した札は公開 |
| The Field's Gift | NO p.11 | +1 Action、+1 コイン | はい | 公開 |
| The Flame's Gift | NO p.11 | 手札の1枚を廃棄してもよい | | 廃棄した札は公開 |
| The Forest's Gift | NO p.11 | +1 Buy、+1 コイン | はい | 公開 |
| The Moon's Gift | NO p.11 | 捨て札を調べ、1枚を山札の上に置いてもよい。捨て札が空なら何もしない（NO p.11） | | 捨て札と置いた札は持ち主だけ（[dominion.md](dominion.md) の Harbinger と同じ読み）。置いたことは公開 |
| The Mountain's Gift | NO p.11 | Silver を1枚獲得する | | 公開 |
| The River's Gift | NO p.11 | このターンの終わりに +1 Card。次の手札を引いた後に引く（NO p.11） | はい | 引いた札は持ち主だけ |
| The Sea's Gift | NO p.11 | +1 Card | | 引いた札は持ち主だけ |
| The Sky's Gift | NO p.11 | 手札3枚を捨てて Gold を1枚獲得してもよい。捨てると決めて手札が3枚未満なら、全部を捨て、Gold は得ない（NO p.11、W祝福） | | 捨てた枚数と一番上、獲得は公開 |
| The Sun's Gift | NO p.11 | 山札の上 4 枚を見て、好きな数を捨て、残りを好きな順で戻す。山札が足りなければ先に混ぜる（D2 p.8） | | 見た札と戻した順は持ち主だけ。捨てた枚数と一番上は公開 |
| The Swamp's Gift | NO p.11 | Will-o'-Wisp を1枚獲得する。山が空なら何もしない | | 公開 |
| The Wind's Gift | NO p.11 | +2 Cards の後、手札2枚を捨てる。強制で、引けた数によらず、手札が足りなければ全部を捨てる（W祝福） | | 引いた札は持ち主だけ。捨てた枚数と一番上は公開 |

- 捨てる札が何枚かある時は、同時に捨てる。1枚目の捨てで起きることを挟まない（W祝福）。
- 前に置く3枚も、得るものは受けた時に得る。札が前にあることは、山札と捨て札に入らないことだけを変える（NO p.3）。

## Hex 12 枚

出典は NO p.10、p.11 の注と p.11 の画像、数は W呪詛でも確かめた。「受けた人」は Hex に従うプレイヤーである。

| Hex | 頁 | 受けた人がすること | 見えるもの |
|---|---|---|---|
| Bad Omens | NO p.10 | 山札を全部捨て札に置き、捨て札から Copper 2枚を山札の上に置く。2枚ない時は、ある数だけ置き、捨て札を全部公開する（NO p.10、W呪詛） | 置いた Copper は公開。捨て札の一番上は、山札を置いた時と、Copper を取り終えた後に公開。2枚は捨て札に目を通しながら一度に置く1つの行いなので、1枚目を取った後に一番上になる札は見えない（仮定、[Q-0310](../open-questions.md)。どの出典も、間の一番上には触れない）。足りない時の捨て札は公開。それ以外の中身は持ち主だけ |
| Delusion | NO p.10 | Deluded も Envious も持っていなければ、Deluded を取る | 公開 |
| Envy | NO p.10 | Deluded も Envious も持っていなければ、Envious を取る | 公開 |
| Famine | NO p.10 | 山札の上 3 枚を公開し、Action を全部捨て、残りを山札に入れて混ぜる（NO p.10）。残りがなくても混ぜる（W呪詛） | 公開した3枚は両方が見る。混ぜた後の山札の順番は誰も知らない |
| Fear | NO p.10 | 手札が 5 枚以上なら、Action か財宝を1枚選んで捨てる。どちらもなければ手札を全部公開する（NO p.10） | 捨てた札、または手札全部が公開 |
| Greed | NO p.11 | Copper を1枚、山札の上に獲得する | 公開 |
| Haunting | NO p.11 | 手札が 4 枚以上なら、1枚を選んで山札の上に置く | 置いた札は持ち主だけ |
| Locusts | NO p.10 | 山札の一番上を廃棄する。Copper か Estate なら Curse を獲得し、ほかの札なら、廃棄した札と種類を1つ以上共有し、より安い Supply の札を選んで獲得する。対象がなければ何も獲得しない（NO p.10、W呪詛） | 廃棄した札と獲得した札は公開 |
| Misery | NO p.11 | Miserable も Twice Miserable も持たなければ Miserable を取り、Miserable なら Twice Miserable に裏返し、Twice Miserable なら何もしない（NO p.11） | 公開 |
| Plague | NO p.11 | Curse を1枚、手札に獲得する | 公開 |
| Poverty | NO p.11 | 手札が 3 枚になるまで捨てる | 捨てた枚数と一番上が公開 |
| War | NO p.11 | コストが 3 か 4 コインの札が出るまで山札を公開し、その札を廃棄して、ほかの公開した札を捨てる（NO p.11） | 公開した札は全部両方が見る |

- Locusts の「より安い」は、今のコストで比べる。Potion と Debt を含むコストの比べ方は Q-0008 に従う。山札が空なら先に混ぜ、札がなければ何もしない。
- War は、Potion か Debt を含むコストを 3 か 4 と数えない（W呪詛）。山札が尽きたら、公開した札を除いた捨て札を混ぜて続ける。それでも出なければ、何も廃棄せず、公開した札を全部捨てる（NO p.11、W呪詛）。廃棄で起きることを解決する時、ほかの公開した札はまだ捨て札にない（W呪詛）。
- Greed と Plague の獲得は捨て札を通らず、指定の場所に入る（W呪詛）。山が空なら何もしない。

## State

| State | 頁 | 効果 | 取る、返す |
|---|---|---|---|
| Deluded | NO p.10 | Buy フェイズの開始時に返し、そのターンは Action の札を買えない（NO p.10） | Delusion で取る |
| Envious | NO p.10 | Buy フェイズの開始時に返し、そのターンは Silver と Gold が各 1 コインになる（NO p.10） | Envy で取る |
| Miserable | NO p.11 | ゲーム終了の得点で −2（NO p.11） | 最初の Misery で取り、返さない |
| Twice Miserable | NO p.11 | ゲーム終了の得点で −4。Miserable の −2 と足さない（NO p.11） | 2 回目の Misery で裏返す |
| Lost in the Woods | NO p.10 | 持つ人は、自分のターンの始めに手札を1枚捨てて Boon を1枚受けてもよい。任意である | Fool で取る。別のプレイヤーが Fool で取るまで持つ |

- Lost in the Woods の Boon は、ターンの始めの窓でほかの効果と順を選んで受ける。手札がなければ捨てられず、受けられない。
- ターンの始めの効果を解決している間に Lost in the Woods を取った場合（Ghost が脇の Fool を使う時）は、そのターンの始めにも使える（読み。W呪詛の Buy フェイズ開始時の扱いと同じ形、[turn-structure.md](../turn-structure.md) の W3）。
- Lost in the Woods で捨てた札は、捨て札の一番上になるので、両方が見る（Q-0009 の回答）。捨てるかどうかと、受けた Boon も公開である。
- State のうち、Lost in the Woods だけは Hex で取らず、2人で1枚を取り合う。
- Deluded と Envious は、返すまで何もしない（W呪詛）。自分のターンの Buy フェイズの開始より前に取れば、そのターンに働く。開始時の効果を解決している間に取った場合（開始時の Market Towns で使った Leprechaun など）も、すぐに返してそのターンに働く。開始時の効果が終わった後に取れば、次の Buy フェイズの開始で働く（NO p.10、W呪詛）。返すと、同じプレイヤーは次の Delusion か Envy で取り直せる。
- 開始の時点は、最初の財宝を出す前である。
- Deluded は購入だけを止める。ほかの方法の獲得と、Action の種類を持たない札の購入はできる。Werewolf は Action なので買えない（W呪詛）。Inheritance を買ったプレイヤーは、自分のターンの Estate が Action なので、Deluded の間は Estate も買えない（IN屋敷からの読み）。
- Envious は、そのターンに後から出す Silver と Gold にも効く（W呪詛）。ほかの財宝と、Merchant の追加のコインは変わらない（NO p.10、Merchant の方は読み）。
- Miserable は Hex を受けた人が取る。2人とも持てる（W呪詛）。

## ほかの拡張の札との関係

ここで起きる選択と移動は、次のものが公開である。使い直す札の選択、Royal Carriage を呼ぶこと、Moat の公開、Way の選択、置いたまま使う札の選択、Reckless の札が山に戻ること。引いた札は持ち主だけが見る。

### Throne Room と Royal Carriage

| 札 | Throne Room | Royal Carriage |
|---|---|---|
| Druid | 2回とも Boon を選び直せる（Wドルイド） | 使った後に呼ぶと、もう一度選んで受ける |
| Werewolf | Action フェイズなら合わせて 6 枚引く。Night フェイズなら（道筋は「Night フェイズ」の節）使用ごとに Hex を1枚めくり、合わせて2枚になる（読み） | Action フェイズに呼べば +3 Cards、Night に呼べば Hex がもう1枚出る（W人狼、RC詳細） |
| Pooka | 各回に廃棄を選べる | もう一度、廃棄を選ぶ |

- Werewolf の使い直しは新しい使用なので、Reaction も使用ごとに公開する（Q-0013 の回答）。
- Throne Room と Royal Carriage は、これらの札のために場に残らない（3枚とも Duration でない）。
- ほかの王国の Action の札は、指示を2回目もそのままたどる。結果が変わるのは次の札である。
  - Conclave: 2回目は、1回目で使った札が場にあれば同じ名前を使えない。
  - Tormentor: Throne Room が場にあるので Hex の側になる。Leprechaun は場の枚数に Throne Room が入る。
  - Tragic Hero、Pixie、Wish: 1回目で場を離れると、2回目は自分を動かせない。各カードの項を参照。
  - Secret Cave: 回ごとに捨てるかを選ぶ。どちらかで +3 コインを得るなら、Throne Room も場に残る（[seaside.md](seaside.md) の Duration の決まり）。
- Night の札と財宝は Action でないので、Throne Room と Royal Carriage は扱えない（Werewolf を除く）。
- Royal Carriage は、使った後に場を離れた札（廃棄した Pixie と Tragic Hero、山に戻した Wish）には呼べない（E2021 の Royal Carriage の文面）。

### Moat

- Werewolf の使用に Moat を公開すると、その使用は公開した人に効かない。Night なら Hex に従わないが、Hex は1枚めくる（W呪詛、W人狼）。Action フェイズなら、守るものがなくても公開できる（W人狼）。
- Skulk、Tormentor、Vampire、Idol、Raider も Attack で、同じ時点に公開できる。公開した人は、Skulk、Tormentor、Vampire の Hex に従わず、Idol の Curse を受けず、Raider で捨てない。Hex は1枚めくる（W呪詛）。
- Vampire の獲得と交換、Idol の Boon、Tormentor の Imp は、使ったプレイヤーの側で起き、Moat で止まらない。
- Guardian で守られたプレイヤーにも、これらの Attack は同じように効かない。守られていても Reaction は公開できる（NO p.7）。
- Boon、Cursed Gold、Attack でない原因の Hex には、Moat は働かない。

### Way of the Mouse

- Druid、Werewolf、Pooka の使用は、どれも Way を選べる。Way を選ぶと、札の指示を何もしない（ME p.3）。Boon を選ばず、Buy を得ず、引かず、Hex をめくらず、廃棄しない。
- Werewolf は、Way を選んでも Attack の使用で、Reaction の公開は Way の選択より前である（ME p.3）。
- Druid はコストが 2 なので、脇の札にできる（ME p.14）。その時は Boon の準備をし、Way で使うたびに脇の3枚から受ける。Werewolf と Pooka は脇の札にできない。
- 脇の札にできる Nocturne の札は、コスト 2 か 3 で Duration でない Action の Druid、Faithful Hound、Fool、Leprechaun、Pixie、Tracker である。脇の札の準備を行う（ME p.14、NO p.3）。Druid、Fool、Pixie、Tracker は Boon の山と Will-o'-Wisp の山、Druid はさらに脇の3枚、Fool はさらに Lost in the Woods である。Leprechaun は Hex の山、Deluded / Envious と Miserable / Twice Miserable の札、Wish の山である。Fool、Pixie、Tracker の Heirloom は Q-0110 の読みに従う。Faithful Hound に準備はない。Way で使うと、札は動かないので、Pixie は自分を廃棄できず Boon を受けない。Faithful Hound は 2 枚引くだけである（読み）。

### Band of Misfits、Overlord、Inheritance の Estate

置いたまま使える札は次のとおりである。コストは今の値で比べるので、Cheap の山は表の右の列になる。

| 使う札 | 置いたまま使える | Cheap の時に増える |
|---|---|---|
| Band of Misfits（コスト 5 未満） | Bard、Blessed Village、Conclave、Druid、Faithful Hound、Fool、Leprechaun、Necromancer、Pixie、Shepherd、Skulk、Tracker | Cursed Village、Pooka、Sacred Grove、Tormentor、Tragic Hero、Werewolf |
| Overlord（5 コイン以下） | 上の 12 種と、Cursed Village、Pooka、Sacred Grove、Tormentor、Tragic Hero、Werewolf | |
| Inheritance の Estate（4 コイン以下を脇に置く） | Band of Misfits の 12 種 | Band of Misfits の 6 種 |

- どれも Supply の王国の Action の札で、Duration でも Command でもないものに限る（E2025）。Secret Cave、Night の札だけを持つ札、Cemetery、Idol は使えない。
- 従うのは置いたままの札の指示で、その使用も Action の札の使用である。Werewolf は、借りる札が Action フェイズに使われるので +3 Cards になる（BM詳細、IN屋敷）。Night フェイズに使われた時（「Night フェイズ」の節の道筋）は Hex をめくる（読み）。Attack の使用なので、Reaction の時点がある（読み）。
- Druid は、王国の Druid と同じ脇の3枚を使う。
- Pooka の廃棄と引く効果は、自分を動かさないので、そのまま働く。
- Pixie と Tragic Hero は自分を廃棄できず、Wish は Supply にないので置いたまま使えない。札の指示の「場の札」は、使う札（Overlord など）が場にあることに注意する（Leprechaun、Tormentor）。
- Fate や Doom の札を置いたまま使う時は、Boon と Hex の準備は、Supply にその札があるので済んでいる。

### Possession

- 操る人が、操られた人の決定を全部する（AL p.5）。どの Boon を Druid で選ぶか、Pooka で廃棄するか、Cursed Gold を出すか、Werewolf を使うかも操る人が決める。
- Boon と State は、操られた人が受け、持つ。「カード」でなく獲得でないので、操る人には移らない（NO p.3、AL p.5 からの読み）。
- 操られた人の獲得は操る人が得る（AL p.5）。Cursed Gold の Curse、The Earth's Gift の札、Silver、Gold、Will-o'-Wisp は、操る人の捨て札に行く。ただし The Earth's Gift で Ghost Town などの手札に獲得する札を得れば、操る人の手札に入る（読み）。
- 操られた人の札の廃棄（Pooka、The Flame's Gift）は脇に置き、ターンの終わりに操られた人の捨て札に戻す（AL p.5）。
- 戻すことと The River's Gift の引く効果は、どちらもターンの終わりに起き、順番は操る人が決める（PO詳細）。先に戻せば、引く時の混ぜ直しに戻した札が入りうる。
- 操られたターンに Night で Werewolf を使うと、Hex を受けるのは操る人である。その決定は操る人自身のもので、廃棄した札は脇に置かない。Moat は操る人が自分の手札から公開する。
- 前から Deluded か Envious を持っていれば、操られたターンの Buy フェイズの始めに返し、そのターンに効く。
- トークンは受けた人に残る。Debt だけが操る人に行く（POトークン）。
- 操られた人の Night の札の使用、Hex の相手、Attack の相手は、操られた人から見て決まる。Skulk、Vampire、Raider の相手は操る人である。
- 操られた人が獲得するはずの札は操る人が得て、獲得で起きること（Cursed Village の Hex、Skulk の Gold、Cemetery の廃棄、Blessed Village の Boon、手札に入る札）は操る人が受ける（読み。AL p.5 と [turn-structure.md](../turn-structure.md) の手順 8.1）。
- Devil's Workshop と Monastery が数える、操られた人の獲得は 0 である（「このターンに獲得した札」の節）。
- 操られた人の廃棄した札は脇に置くので、Necromancer は使えない（読み）。

### Outpost と Caravan

- Outpost のターンも1つのターンである。Night フェイズがあり、前に置いた Boon はそのターンの Clean-up で戻る。The River's Gift の1枚は、3 枚の手札を引いた後に引く（NO p.11。追加ターンの決まりは [turn-structure.md](../turn-structure.md)）。持っている Deluded か Envious は、そのターンの Buy フェイズの始めで返す。
- 追加ターンでも、Night-Duration の次のターンの効果と Lost in the Woods はそのプレイヤーの次のターンに働く。Outpost のターンが先に来れば、Guardian の守りはその前に終わる。
- Caravan には、この文書の札との特別な決まりがない。Caravan の次のターンの1枚はターンの始めに引き、Hex は場の Caravan に触れない（読み）。

### Cheap と Reckless

Trait は Action か Treasure の王国の山に付く（PL p.3、p.4）。Cemetery と Night の札だけを持つ札の山、Heirloom と Supply の外の札の山には付かない。以下は Druid、Werewolf、Pooka に付く場合である。ほかの王国の Action の札の山にも同じ決まりで付く。

- Cheap（PL p.7）: その山の札のコストが、ゲームを通して 1 下がる。Druid は 1、Werewolf と Pooka は 4 になる。4 になった Werewolf と Pooka は War の対象になり、Band of Misfits と Inheritance で使える。
- Reckless（PL p.8、W無謀な）: 1回の使用で指示に2回従い、場から捨てる時は山に戻す。使用は1回なので、Reaction の公開は指示の前に1回で、2回分に効く。
  - Druid: +1 Buy と Boon の選択を2回。
  - Werewolf: Action フェイズは +3 Cards を2回、Night は Hex を2枚めくる。
  - Pooka: 廃棄の選択と引く効果を2回。
  - Way を選ぶと、指示を2回たどらない。捨てる時に山へ戻すのは同じである。
  - 置いたまま使う時は2回従う。場にないので、山には戻らない。

### 得点とゲームの終了

- State の Miserable と Twice Miserable は、終了の得点で引く（NO p.11）。
- Cemetery は 2 点。Pasture は持っている Estate 1 枚につき 1 点（NO p.9）。脇に置いた札と、Crypt の下の札も持ち札である。
- Boon、Hex、State は「カード」でないので、持ち札の枚数に数えない（NO p.3）。Heirloom、Spirit、Zombie、Wish、Bat は持ち札に数える。Cursed Gold で獲得した Curse は −1 点である。
- この文書の札、Boon、Hex は、勝利点トークンを与えない。Tomb があれば、この文書の札、Boon、Hex による廃棄で、廃棄したプレイヤーがトークンを得る（EM p.14）。
- Curse の山は、Cursed Gold や Plague で空になれば、終了条件の山に数える（D2 p.6）。

## エンジンのテスト

エンジンは、この文書の札のうち Pooka、Cursed Gold、Druid、Will-o'-Wisp、Werewolf、Bard、Tragic Hero、Conclave、Cobbler、Raider、Skulk、Cursed Village、Idol、Shepherd、Pasture、Pixie、Goat、Fool、Lucky Coin、Den of Sin、Ghost Town、Night Watchman、Tracker、Pouch、12 枚の Boon、12 枚の Hex と、State（Deluded、Envious、Miserable、Twice Miserable、Lost in the Woods）を動かす。Ghost Town、Night Watchman、Tracker、Pouch のテストは `engine/src/selfcheck/moved_b.rs` にある。ほかのテストは `engine/src/cards/nocturne/` の `pooka.rs`、`cursed_gold.rs`、`druid.rs`（Boon を含む）、`will_o_wisp.rs`、`werewolf.rs`（Hex と State を含む）にあり、Boon の山のDen of Sin のテストは `den_of_sin.rs` にある。ほかのテストは `engine/src/turn.rs` にある。

| 規則 | テスト |
|---|---|
| 初期デッキと Copper の山 48 枚。Supply に Cursed Gold はない | `each_player_starts_with_the_heirloom_in_place_of_a_copper` |
| 財宝を廃棄して 4 枚引くか、何もしない | `a_treasure_is_trashed_for_four_cards_or_nothing_happens` |
| Cursed Gold は選べない | `cursed_gold_alone_cannot_be_trashed` |
| 廃棄で起きることが引く前に終わる | `the_trash_resolves_before_the_draw` |
| Throne Room、Reckless | `throne_room_on_pooka_asks_twice`、`a_reckless_pooka_asks_twice_in_one_play` |
| Overlord は選べ、Band of Misfits と Inheritance は Cheap の時だけ | `a_card_that_plays_supply_cards_plays_pooka_by_its_cost`、`a_cheap_pooka_is_played_through_an_estate` |
| Way を選べば廃棄しない。脇の札にはならない | `pooka_used_for_the_way_trashes_nothing`、`pooka_cannot_be_the_way_s_card` |
| 廃棄した札は公開、引いた札は隠れる | `the_cards_drawn_are_hidden_and_the_card_trashed_is_public` |
| Cursed Gold の 3 コインと Curse。まとめて出す選択肢は出さない | `played_it_gives_three_coins_and_a_curse_and_play_all_never_plays_it` |
| Curse の山が空ならコインだけ | `with_no_curse_left_it_gives_the_coins_alone` |
| Possession のターンの Curse は操る人へ | `under_possession_the_possessor_gains_the_curse` |
| 購入と獲得の対象にならない | `no_buy_and_no_gain_offers_it` |
| Copper の山は空の山に数え、Cursed Gold は数えない | `an_empty_copper_pile_counts_and_the_heirloom_does_not` |
| 3つの Boon を表向きに置き、残りの 9 枚を山にする。Way の脇の Druid でも同じ | `setup_deals_three_boons_and_the_wisps_for_a_druid_in_the_kingdom_or_under_the_way` |
| Druid の Boon は必ず選び、Druid の脇に残る | `a_boon_must_be_chosen_and_stays_with_druid` |
| 受けるたびに指示に従う（Throne Room、Reckless） | `each_receipt_gives_its_action_buy_and_coin_again` |
| The River's Gift は次の手札の後に、受けた回数だけ引く。札が足りない時、Outpost のターン | `the_river_s_gift_draws_after_the_next_hand_once_for_each_receipt`、`the_river_s_gift_draws_what_there_is`、`the_river_s_gift_before_and_in_an_outpost_turn` |
| Possession のターンは操る人が選び、操られた人が受ける。ターンの終わりの順も操る人が選ぶ | `under_possession_the_possessor_chooses_and_the_possessed_player_receives`、`the_possessor_orders_the_river_s_gift_and_the_return_of_the_trash` |
| The Earth's Gift | `the_earth_s_gift_turns_a_treasure_into_a_card_of_four_or_less` |
| The Flame's Gift と Tomb | `the_flame_s_gift_may_trash_a_card_from_hand` |
| The Moon's Gift。操る人は捨て札を見る | `the_moon_s_gift_may_put_a_discarded_card_onto_the_deck` |
| The Mountain's Gift、The Sea's Gift | `the_mountain_s_gift_gains_a_silver_and_the_sea_s_gift_draws` |
| The Sky's Gift。3 枚に足りなければ全部捨てて Gold はない | `the_sky_s_gift_gives_a_gold_for_three_cards_only` |
| The Sun's Gift | `the_sun_s_gift_discards_some_of_the_top_four_and_orders_the_rest`、`the_sun_s_gift_with_a_short_deck` |
| The Swamp's Gift と、Supply の外の Will-o'-Wisp の山 | `will_o_wisps_come_from_the_swamp_s_gift_only_and_their_empty_pile_ends_nothing` |
| The Wind's Gift | `the_wind_s_gift_draws_two_and_discards_two` |
| Band of Misfits、Overlord、Inheritance の Estate は Druid を使えて、Will-o'-Wisp は選べない | `cards_that_play_druid_where_it_lies_receive_one_of_the_same_three` |
| Way of the Mouse の脇の Druid、Way で使う Druid | `way_of_the_mouse_plays_a_druid_set_aside_or_skips_a_druid_s_boons` |
| Boon の山が空なら捨て札だけを混ぜる。手元に置く Boon は Clean-up で捨て札へ | `the_deck_is_the_discard_pile_shuffled_and_nothing_else`、`a_kept_boon_stays_in_front_of_its_receiver_until_clean_up`、`a_boon_being_followed_is_not_in_the_discard_pile_yet` |
| Will-o'-Wisp は 2 コインまでの札を手札に入れ、ほかは両者に見えたまま山札に残す。コストは今の値 | `the_card_turned_up_goes_to_the_hand_up_to_two_coins` |
| Will-o'-Wisp の公開の前のシャッフル、札がない時 | `it_shuffles_for_the_reveal_and_does_nothing_with_no_card_left` |
| Throne Room、Vassal、Royal Carriage、Way は Will-o'-Wisp を使える | `cards_that_play_an_action_card_play_it` |
| Doom の札がある時だけ 12 枚の Hex を用意する | `setup_brings_the_twelve_hexes_for_a_doom_card_only` |
| Werewolf は Night でなければ 3 枚引き、Night なら Hex を1枚めくる。Action は使わない | `werewolf_draws_by_day_and_hexes_by_night` |
| Night には Night の札だけを使い、買わない。Debt は返せる | `nothing_is_bought_and_no_treasure_played_at_night` |
| 1回の Night の 2 枚の Werewolf は Hex を1枚ずつめくる。空の山は捨て札を混ぜる | `two_werewolves_in_one_night_and_the_deck_shuffled_again` |
| 1人が次の Hex を受け、捨て札に置く | `one_player_receives_the_next_hex_and_it_is_discarded` |
| Moat は Hex より先に見せ、誰も従わなくても1枚めくる | `moat_comes_before_the_hex_which_is_turned_over_for_nobody` |
| Hex に従った人の手札、山札、捨て札について相手が知るのは、公開して動かした札と見せた札だけ | `each_hex_shows_the_other_player_only_what_it_moves_in_the_open`、`a_hex_that_finds_nothing_shows_what_it_looked_through` |
| Bad Omens | `bad_omens_leaves_two_coppers_on_the_deck_or_shows_the_pile` |
| Delusion と Envy は、どちらかの面を持てば何もしない | `delusion_and_envy_give_one_state_between_them` |
| Famine。戻す札がなくても混ぜる | `famine_discards_the_actions_of_three_and_shuffles_the_rest` |
| Fear は手札 5 枚から。Inheritance を買った人のターンは Estate も捨てさせる | `fear_takes_an_action_or_a_treasure_from_five_cards`、`fear_asks_for_an_inherited_estate` |
| Greed と Plague は捨て札を通らない。山が空なら何もない | `greed_and_plague_gain_past_the_discard_pile` |
| Haunting は手札 4 枚から。戻した札は相手に見えない | `haunting_puts_a_card_back_unseen_from_four_cards` |
| Locusts の種別とコスト（減額、Potion、Debt） | `locusts_trashes_the_top_card_for_a_cheaper_one_of_its_types`、`locusts_compares_potion_and_debt` |
| Misery は 2 点、次に 4 点 | `misery_costs_two_points_then_four` |
| Poverty | `poverty_leaves_three_cards` |
| War。混ぜ直しに公開した札は入らない | `war_trashes_the_first_card_of_three_or_four` |
| Locusts と War の廃棄に働く Tomb は、受けた人のトークン | `tomb_gives_the_receiver_of_locusts_and_war_the_token` |
| Deluded と Envious は次の Buy フェイズの始めに返し、そのターンだけ効く | `deluded_keeps_actions_out_of_one_buy_phase`、`envious_makes_silver_and_gold_one_coin_for_a_turn` |
| Buy フェイズの後に取った State は次の Buy フェイズを待つ。Outpost のターンも数える | `a_state_waits_for_the_next_buy_phase_an_outpost_turn_s_included` |
| Inheritance の Estate は、買った人のターンだけ Deluded で買えない | `deluded_keeps_an_inherited_estate_out` |
| Possession のターンの Werewolf と State | `under_possession_the_possessor_is_hexed_and_the_possessed_player_s_state_returned` |
| Throne Room、Reckless、Royal Carriage | `throne_room_and_reckless_do_it_twice`、`royal_carriage_repeats_the_hex_at_night` |
| Way of the Mouse と、その脇の Vassal が Night に使う札 | `way_of_the_mouse_at_night` |
| 指示を借りる札（Overlord、Band of Misfits、Estate）は 3 枚引き、Night に使えない | `cards_that_borrow_werewolf_draw_and_are_no_night_cards` |
| Boon の山と Hex の山は別である | `boons_and_hexes_are_apart` |
| Bard はコインの後に次の Boon を受ける。Throne Room などで使うたびに1枚 | `two_coins_and_the_next_boon`、`every_play_receives_a_boon`、`an_empty_deck_is_the_discard_pile_shuffled`、`a_possessed_player_receives_the_boon` |
| Tragic Hero は引いた後の手札を数える。廃棄できなくても財宝は得る | `eight_cards_after_the_draw_trash_it_for_a_treasure`、`a_hero_that_cannot_be_trashed_still_gains`、`a_short_deck_reshuffles_and_an_empty_one_keeps_the_hero`、`with_no_treasure_left_the_hero_is_trashed_for_nothing` |
| Conclave は場にない名前の Action だけを使える。断っても手札は伝わらない | `an_action_of_another_name_is_played_for_an_action`、`declined_it_gives_the_coins_alone`、`a_throne_room_cannot_play_the_same_name_twice`、`every_way_of_playing_it_offers_the_action`、`a_declined_conclave_shows_no_hand` |
| Cobbler は次のターンの始めに手札へ獲得する | `next_turn_a_card_of_four_or_less_to_the_hand`、`two_cobblers_gain_twice` |
| Raider は 5 枚の相手に場の札と同じ名前を捨てさせるか手札を公開させる。次のターンに 3 コイン | `five_cards_discard_a_copy_of_a_card_in_play`、`with_no_such_card_the_hand_is_shown_and_four_cards_are_safe`、`moat_blocks_it`、`three_coins_next_turn`、`the_discard_shows_one_card_only` |
| Skulk は使うと相手が Hex を受け、得ると Gold を得る | `a_buy_and_a_hex_for_the_other_player`、`moat_blocks_the_hex_which_is_turned_over_all_the_same`、`a_gained_skulk_brings_a_gold`、`with_no_gold_left_nothing_comes`、`every_play_hexes_again` |
| Cursed Village は手札が 6 枚になるまで引き、得た人が Hex を受ける | `two_actions_and_up_to_six_cards`、`a_short_deck_gives_what_there_is`、`a_gained_cursed_village_hexes_its_gainer`、`every_play_draws_up_to_six` |
| Idol は場の Idol が自分を含めて奇数なら Boon、偶数なら相手に Curse。まとめて出さない | `a_boon_and_then_a_curse`、`play_all_leaves_the_idol`、`moat_and_an_empty_curse_pile_stop_the_curse` |
| Shepherd は公開して捨てた勝利点札 1 枚につき 2 枚引く。引いた札は隠れる | `two_cards_for_each_victory_card_shown_and_discarded`、`none_is_a_choice_and_a_short_deck_gives_what_there_is`、`every_play_asks_again`、`what_is_drawn_stays_hidden` |
| Pasture は 1 コインで、Estate 1 枚につき 1 点 | `a_coin_and_a_point_for_each_estate` |
| Pixie は次の Boon を見て、捨てるか、自分を廃棄して 2 回受ける。Goat は手札を 1 枚まで廃棄する | `a_boon_passed_over_is_discarded_unreceived`、`trashed_it_receives_the_boon_twice`、`a_pixie_already_trashed_receives_nothing`、`every_play_turns_a_boon`、`a_coin_and_an_optional_trash` |
| Fool は Lost in the Woods を持たなければそれを取り、Boon を 3 枚めくって選んだ順に受ける。Lucky Coin は Silver を得る | `three_boons_in_the_order_chosen`、`a_holder_gets_nothing`、`fewer_than_three_boons_are_all_taken`、`each_way_of_playing_it_takes_the_state_once`、`a_coin_and_a_silver` |
| Lost in the Woods はターンの始めに 1 回、手札を 1 枚捨てて Boon を受けてよい | `a_card_for_a_boon_once_at_the_start_of_the_turn`、`declined_it_does_nothing` |
| Possession のターン | `under_possession_the_possessor_gains`、`under_possession_the_possessor_is_not_the_one_hexed`、`under_possession_the_possessor_gains_and_is_hexed`、`under_possession_the_possessor_gains_the_treasure`、`a_possessed_turn_curses_the_other_player`、`a_possessed_turn_draws_for_the_possessed_player`、`a_possessed_turn_decides_for_the_possessed_player`、`a_possessed_turn_plays_the_possessed_players_card`、`a_possessed_player_takes_the_state` |
