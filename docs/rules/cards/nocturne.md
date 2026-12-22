# Nocturne のカード（M1 の試金石の札）

M1 の試金石で使う Nocturne の札について、エンジンがすることを私たちの言葉で書く。対象は、王国の札の Druid、Werewolf、Pooka、ほかの札の Cursed Gold と Will-o'-Wisp、Boon 12 枚、Hex 12 枚、State の Deluded / Envious と Miserable / Twice Miserable、それらが動く共通の決まりである。Nocturne のほかの札は対象にしない。カードの文面は写さない。

## 出典の記号

| 記号 | 出典 |
|---|---|
| NO p.N | `sources/rulebooks/Dominion-Nocturne-Rules.pdf`（2017 年の版）の N ページ目。コインの数はページの画像で読んだ |
| D2 p.N | `sources/rulebooks/text/Dominion2nd.txt` の N ページ目 |
| AL p.5 | `sources/rulebooks/text/Dominion-Alchemy-Rules.txt` の Possession の項 |
| ME p.3、p.14 | `sources/rulebooks/text/Dominion-Menagerie-Rules.txt` の Way と Way of the Mouse |
| PL p.7、p.8 | `sources/rulebooks/text/DomPlunder.txt` の Cheap の項と Reckless の項 |
| EM p.14 | `sources/rulebooks/text/Dominion-Empires-Rules.txt` の Tomb の項 |
| W祝福、W呪詛、Wドルイド、W人狼、Wプーカ、W無謀な | `sources/wiki-jp-crawl/text/` に保存した日本語のドミニオン wiki の同じ名前のページ |
| BM詳細、IN屋敷、RC詳細、PO詳細、POトークン | [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号) |

2017 年のルールブックより後の裁定は wiki のページから取る。2026 年 4 月のエラッタ（wiki の「2026年4月エラッタ」のページ）は Treasury と Royal Galley の変更で、この文書の札に触れない。「読み」と書いた所は、出典が直接は書いておらず、出典の決まりから導いたものである。

コストと種別は `data/cards/nocturne/` と同じである。Deluded / Envious の札は、データでは `Envious / Deluded` という名前である。

## 見えるものの前提

- Boon と Hex の山札の順番は、どちらのプレイヤーにも見えない。めくった札は両方に見える。
- Boon と Hex の捨て札は、一番上だけを見てよい（W祝福、W呪詛）。めくりは全部公開なので、覚えているプレイヤーには、捨て札、手元、Druid の脇、山札のどれにどの札があるかが分かる（Q-0012 の回答は覚えておくことを禁じない）。山札の順番は分からない。
- 何枚かを一度に捨てる時は、相手には枚数と、捨て札の一番上になった1枚が見える（Q-0009 の回答）。一番上の決め方はエンジンに任されている。
- Possession のターンに操る人は、操られた人が見るものを見る（AL p.5、Q-0010 の回答）。

## Night フェイズ

- ターンは Action、Buy、Night、Clean-up の順に進む。Night フェイズは Night の札を使うゲームにある（NO p.3）。
- 手札の Night の札を、何枚でも使える。Action は使わず、使わなくてもよい（NO p.3、W人狼）。
- Night の種類だけを持つ札は、手札から Action フェイズや Buy フェイズに使えない。Werewolf は Action の種類もあるので、どちらのフェイズでも使える（NO p.8）。
- Night に進んだ後は、財宝を出すことも買うこともしない（NO p.3 の順番からの読み）。Debt の返済は、ほかの決定と同じく Night の決定でもできる（Q-0021）。
- Night の札を Night フェイズでない時に使うと、その指示に従う。指示が「Night フェイズなら」と分けている時は、使った時点のターンとフェイズを見る。ターンの始めは Action フェイズに入る（W人狼）。M1 でこれに当たるのは Werewolf だけである。
- ほかの札の指示を借りる札は、借りる先が Werewolf でも、手札から Night に使うことはできない。Band of Misfits（BM詳細）と Inheritance の Estate（IN屋敷）がそうである。Overlord も同じである（読み）。
- Night フェイズに Action の札が使われる道筋が1つある（読み。NO p.8、ME p.14、W人狼、Vassal の決まりからの推論で、この組み合わせを書いた出典はない）。Night に使った Werewolf で Way of the Mouse を選び、脇の札が Vassal だと、Vassal が Night フェイズに働き、山札の上の Action の札を使える。それが Throne Room、Werewolf、指示を借りる札、Druid、Pooka のどれでも、使用は Night フェイズの使用で、フェイズを見る指示（Werewolf）は使った時点のフェイズに従う。
- Night に使った札も、Action の札なら Way を選べる（ME p.3、W人狼）。使った後に場にあれば、Royal Carriage を呼べる（W人狼、RC詳細）。
- 見えるもの: フェイズは公開で、使った札も公開である。

## Boon

- 準備: 王国に Fate の札があれば、12 枚の Boon を混ぜて裏向きの山札にし、Will-o'-Wisp の山を Supply の外に置く（NO p.3）。
- Druid があるゲームでは、先に3枚を表向きで Druid の脇に置く。残る9枚が山札で、脇の3枚は、ほかの札の Boon として出ることがない（NO p.3、p.6）。
- Way of the Mouse の脇の札が Druid なら、同じ準備をする（ME p.14 の、脇の札の準備も行う決まりからの読み）。
- 受ける: 山札の一番上を公開し、書かれたことをする。受けるのは強制で、任意なのは各 Boon が任意とする部分だけである（NO p.3、W祝福）。
- 終わった Boon は Boon の捨て札に置く。The Field's Gift、The Forest's Gift、The River's Gift は、受けたプレイヤーの前に置き、そのターンの Clean-up で捨て札に置く（NO p.3）。
- 山札が空の時に受けるなら、先に捨て札を混ぜて山札にする。全部の Boon が捨て札にある時は、いつ混ぜてもよい（NO p.3）。エンジンは必要な時に混ぜる。出る札の確率は変わらない（読み）。
- 混ぜるのは捨て札だけである。前に置いてある札、Druid の脇の札、今解決している札は入らない（W祝福）。
- 決定は受けたプレイヤーがする。複数のプレイヤーが受ける効果は M1 にない。同時に起きることは、手番のプレイヤーから順に行う（D2 p.9）。
- Boon はゲーム上の「カード」でない。受けることは獲得でなく、場の札にもデッキの札にもならない（NO p.3）。前に置いたままゲームが終わっても、持ち札に数えない（W祝福）。

## Hex

- 準備: 王国に Doom の札があれば、12 枚の Hex を混ぜて裏向きの山札にし、2種類の State の札を用意する（NO p.3）。
- 受ける: 山札の一番上を公開し、書かれたことをして、Hex の捨て札に置く。前に残る Hex はない（NO p.3）。
- 他のプレイヤー全員が受ける効果は、1枚だけをめくり、全員がその1枚に従う（NO p.3）。守られていて従う人がいなくても、1枚めくる（W呪詛）。
- 山札が空になったら、捨て札を混ぜて山札にする（NO p.3）。エンジンは次に必要になった時に混ぜる。M1 の Hex は解決の途中で別の Hex をめくらないので、結果は同じである（読み）。
- 決定は受けたプレイヤーがする。順番は Boon と同じである。
- Hex もゲーム上の「カード」でない（NO p.3）。
- Attack で Hex を受ける時の Reaction は、Hex をめくる前に公開する（W呪詛、W人狼）。

## State

- State はプレイヤーの前に置く札で、持っている間だけ効く。「カード」でなく、取ることは獲得でない（NO p.3）。
- Deluded / Envious と Miserable / Twice Miserable は両面の札で、プレイヤーごとに1枚持てる（各6枚。NO p.2、p.3、W呪詛）。片方のプレイヤーが持っていても、もう片方も同じ State を持てる。
- ゲーム全体で1枚だけの State は Lost in the Woods である（NO p.2、p.3）。M1 では使わない。
- 返すとは、誰のものでもない状態に戻すことで、裏返すことではない（W呪詛）。
- 見えるもの: 誰がどの面を持つかは公開である。

## Heirloom

- 王国の札が Heirloom を指定していれば、各プレイヤーは初期デッキの Copper 1枚をその札に替える。使わない Copper は Copper の山に置く（NO p.2）。
- Pooka の Heirloom は Cursed Gold である（NO p.7）。2人戦の初期デッキは Estate 3、Copper 6、Cursed Gold 1 で、Copper の山は 48 枚になる（60 枚から 12 枚を引く。D2 p.2 の枚数と NO p.2 からの計算）。
- Heirloom は Supply にないので、買えず、Supply からの獲得の対象にならない。
- 見えるもの: 各プレイヤーの初期デッキの内訳は公開である。引いた札は持ち主だけが見る。

## Spirit

- Will-o'-Wisp、Imp、Ghost は Spirit で、Supply の外の山にある（NO p.3、p.6）。M1 で使うのは Will-o'-Wisp だけである。
- Will-o'-Wisp の山は 12 枚である（NO p.2）。Supply の外の山は、空になってもゲームの終了条件に数えない（D2 p.6 は Supply の山を数える）。
- 買えず、Supply から獲得する効果の対象にならない。M1 では The Swamp's Gift だけが獲得させる。

## 王国の札とほかの札

### Druid（コスト 2、Action-Fate）

- +1 Buy の後、脇の3枚の Boon から1枚を選んで受ける。選ぶのは強制である（NO p.6、Wドルイド）。
- 選んだ Boon は Druid の脇から動かない。前に置く種類の Boon も同じである（NO p.6、Wドルイド）。+1 Action やコインはその場で得る。The River's Gift を選んだ時の引く効果は、札が動かなくてもターンの終わりに起きる（NO p.3、p.6、p.11 からの読み）。
- 受けるたびに指示に従う。Throne Room で The River's Gift を2回選べば、ターンの終わりに2枚引く（読み）。Field と Forest も2回分を得る。
- Boon の捨て札と山札は変わらない。
- 見えるもの: 脇の3枚は準備から公開で、どれを選んだかも公開である。

### Werewolf（コスト 5、Action-Night-Attack-Doom）

- 自分の Night フェイズに使うと、相手が次の Hex を受ける。それ以外で使うと +3 Cards（NO p.8）。
- Action フェイズの使用は Action を1つ使う。Night の使用は使わない。
- どちらのフェイズでも Attack の使用なので、使った時に Reaction の時点がある。引く前、Hex をめくる前である（W人狼）。
- 見えるもの: 使った札とフェイズ、めくった Hex は公開である。引いた札は持ち主だけが見る。

### Pooka（コスト 5、Action、Heirloom は Cursed Gold）

- 手札の財宝1枚を廃棄してもよい。Cursed Gold は選べない。廃棄した時は 4 枚引く。廃棄しなければ何も引かない（NO p.7、Wプーカ）。
- 財宝の種類を持てば、ほかの種類があっても選べる。
- 廃棄で起きることは、引く前に解決する（Wプーカ）。
- 見えるもの: 廃棄した札は公開、引いた札は持ち主だけが見る。廃棄しない時、手札は見せない。

### Cursed Gold（コスト 4、Treasure-Heirloom、Supply の外）

- 3 コインを得て、Curse を1枚獲得する（NO p.9 の画像）。
- 出さないこともでき、その時は Curse を獲得しない（NO p.9）。財宝をまとめて出す選択肢は、この札を含めない（読み）。
- 出したら獲得は強制である。Curse の山が空なら、コインだけを得る。
- Envious は Silver と Gold の決まりなので、この札の 3 コインは変わらない（NO p.10）。
- 見えるもの: 出した札と獲得した Curse は公開である。

### Will-o'-Wisp（コスト 0、Action-Spirit、Supply の外）

- +1 Card と +1 Action の後、山札の一番上を公開する。コストが 2 コイン以下なら手札に入れ、そうでなければ山札の上に残す（NO p.9）。
- Potion か Debt を含むコストは、2 コイン以下でない（NO p.9）。コストは公開した時点の値で、値下げが効く（読み）。
- 山札も捨て札も空なら、公開する札がなく、何も起きない。
- 見えるもの: +1 Card で引いた札は持ち主だけが見る。公開した札は両方が見る。山札に残れば、両方が一番上を知る。

## Boon 12 枚

出典は NO p.11 の札の画像と注、数は W祝福でも確かめた。「前に置く」は Clean-up まで持つ札である。

| Boon | すること | 前に置く | 見えるもの |
|---|---|---|---|
| The Earth's Gift | 手札の財宝1枚を捨ててもよい。捨てたら、コスト 4 以下の Supply の札を1枚獲得する（対象があれば必ず） | | 捨てた札と獲得した札は公開 |
| The Field's Gift | +1 Action、+1 コイン | はい | 公開 |
| The Flame's Gift | 手札の1枚を廃棄してもよい | | 廃棄した札は公開 |
| The Forest's Gift | +1 Buy、+1 コイン | はい | 公開 |
| The Moon's Gift | 捨て札を調べ、1枚を山札の上に置いてもよい。捨て札が空なら何もしない（NO p.11） | | 捨て札と置いた札は持ち主だけ（[dominion.md](dominion.md) の Harbinger と同じ読み）。置いたことは公開 |
| The Mountain's Gift | Silver を1枚獲得する | | 公開 |
| The River's Gift | このターンの終わりに +1 Card。次の手札を引いた後に引く（NO p.11） | はい | 引いた札は持ち主だけ |
| The Sea's Gift | +1 Card | | 引いた札は持ち主だけ |
| The Sky's Gift | 手札3枚を捨てて Gold を1枚獲得してもよい。捨てると決めて手札が3枚未満なら、全部を捨て、Gold は得ない（NO p.11、W祝福） | | 捨てた枚数と一番上、獲得は公開 |
| The Sun's Gift | 山札の上 4 枚を見て、好きな数を捨て、残りを好きな順で戻す。山札が足りなければ先に混ぜる（D2 p.8） | | 見た札と戻した順は持ち主だけ。捨てた枚数と一番上は公開 |
| The Swamp's Gift | Will-o'-Wisp を1枚獲得する。山が空なら何もしない | | 公開 |
| The Wind's Gift | +2 Cards の後、手札2枚を捨てる。強制で、引けた数によらず、手札が足りなければ全部を捨てる（W祝福） | | 引いた札は持ち主だけ。捨てた枚数と一番上は公開 |

- 捨てる札が何枚かある時は、同時に捨てる。1枚目の捨てで起きることを挟まない（W祝福）。
- 前に置く3枚も、得るものは受けた時に得る。札が前にあることは、山札と捨て札に入らないことだけを変える（NO p.3）。

## Hex 12 枚

出典は NO p.10、p.11 の注と p.11 の画像、数は W呪詛でも確かめた。「受けた人」は Hex に従うプレイヤーである。

| Hex | 受けた人がすること | 見えるもの |
|---|---|---|
| Bad Omens | 山札を全部捨て札に置き、捨て札から Copper 2枚を山札の上に置く。2枚ない時は、ある数だけ置き、捨て札を全部公開する（NO p.10、W呪詛） | 置いた Copper は公開。捨て札の一番上も公開。足りない時の捨て札は公開。それ以外の中身は持ち主だけ |
| Delusion | Deluded も Envious も持っていなければ、Deluded を取る | 公開 |
| Envy | Deluded も Envious も持っていなければ、Envious を取る | 公開 |
| Famine | 山札の上 3 枚を公開し、Action を全部捨て、残りを山札に入れて混ぜる（NO p.10）。残りがなくても混ぜる（W呪詛） | 公開した3枚は両方が見る。混ぜた後の山札の順番は誰も知らない |
| Fear | 手札が 5 枚以上なら、Action か財宝を1枚選んで捨てる。どちらもなければ手札を全部公開する（NO p.10） | 捨てた札、または手札全部が公開 |
| Greed | Copper を1枚、山札の上に獲得する | 公開 |
| Haunting | 手札が 4 枚以上なら、1枚を選んで山札の上に置く | 置いた札は持ち主だけ |
| Locusts | 山札の一番上を廃棄する。Copper か Estate なら Curse を獲得し、ほかの札なら、廃棄した札と種類を1つ以上共有し、より安い Supply の札を選んで獲得する。対象がなければ何も獲得しない（NO p.10、W呪詛） | 廃棄した札と獲得した札は公開 |
| Misery | Miserable も Twice Miserable も持たなければ Miserable を取り、Miserable なら Twice Miserable に裏返し、Twice Miserable なら何もしない（NO p.11） | 公開 |
| Plague | Curse を1枚、手札に獲得する | 公開 |
| Poverty | 手札が 3 枚になるまで捨てる | 捨てた枚数と一番上が公開 |
| War | コストが 3 か 4 コインの札が出るまで山札を公開し、その札を廃棄して、ほかの公開した札を捨てる（NO p.11） | 公開した札は全部両方が見る |

- Locusts の「より安い」は、今のコストで比べる。Potion と Debt を含むコストの比べ方は Q-0008 に従う。山札が空なら先に混ぜ、札がなければ何もしない。
- War は、Potion か Debt を含むコストを 3 か 4 と数えない（W呪詛）。山札が尽きたら、公開した札を除いた捨て札を混ぜて続ける。それでも出なければ、何も廃棄せず、公開した札を全部捨てる（NO p.11、W呪詛）。廃棄で起きることを解決する時、ほかの公開した札はまだ捨て札にない（W呪詛）。
- Greed と Plague の獲得は捨て札を通らず、指定の場所に入る（W呪詛）。山が空なら何もしない。

## State

| State | 効果 | 取る、返す |
|---|---|---|
| Deluded | 次に Buy フェイズが始まる時に返し、そのターンは Action の札を買えない（NO p.10） | Delusion で取る |
| Envious | 次に Buy フェイズが始まる時に返し、そのターンは Silver と Gold が各 1 コインになる（NO p.10） | Envy で取る |
| Miserable | ゲーム終了の得点で −2（NO p.11） | 最初の Misery で取り、返さない |
| Twice Miserable | ゲーム終了の得点で −4。Miserable の −2 と足さない（NO p.11） | 2 回目の Misery で裏返す |

- Deluded と Envious は、返すまで何もしない（W呪詛）。自分のターンの Buy フェイズの開始より前に取れば、そのターンに働き、後に取れば、次の Buy フェイズの開始で働く（NO p.10、W呪詛）。返すと、同じプレイヤーは次の Delusion か Envy で取り直せる。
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

### Moat

- Werewolf の使用に Moat を公開すると、その使用は公開した人に効かない。Night なら Hex に従わないが、Hex は1枚めくる（W呪詛、W人狼）。Action フェイズなら、守るものがなくても公開できる（W人狼）。
- Boon、Cursed Gold、Attack でない原因の Hex には、Moat は働かない。

### Way of the Mouse

- Druid、Werewolf、Pooka の使用は、どれも Way を選べる。Way を選ぶと、札の指示を何もしない（ME p.3）。Boon を選ばず、Buy を得ず、引かず、Hex をめくらず、廃棄しない。
- Werewolf は、Way を選んでも Attack の使用で、Reaction の公開は Way の選択より前である（ME p.3）。
- Druid はコストが 2 なので、脇の札にできる（ME p.14）。その時は Boon の準備をし、Way で使うたびに脇の3枚から受ける。Werewolf と Pooka は脇の札にできない。

### Band of Misfits、Overlord、Inheritance の Estate

置いたまま使える札は次のとおりである。コストは今の値で比べるので、Cheap の山は表の右の列になる。

| 使う札 | 置いたまま使える | Cheap の時に増える |
|---|---|---|
| Band of Misfits（より安い） | Druid | Werewolf、Pooka |
| Overlord（5 コイン以下） | Druid、Werewolf、Pooka | |
| Inheritance の Estate（4 コイン以下を脇に置く） | Druid | Werewolf、Pooka |

- 従うのは置いたままの札の指示で、その使用も Action の札の使用である。Werewolf は、借りる札が Action フェイズに使われるので +3 Cards になる（BM詳細、IN屋敷）。Night フェイズに使われた時（「Night フェイズ」の節の道筋）は Hex をめくる（読み）。Attack の使用なので、Reaction の時点がある（読み）。
- Druid は、王国の Druid と同じ脇の3枚を使う。
- Pooka の廃棄と引く効果は、自分を動かさないので、そのまま働く。

### Possession

- 操る人が、操られた人の決定を全部する（AL p.5）。どの Boon を Druid で選ぶか、Pooka で廃棄するか、Cursed Gold を出すか、Werewolf を使うかも操る人が決める。
- Boon と State は、操られた人が受け、持つ。「カード」でなく獲得でないので、操る人には移らない（NO p.3、AL p.5 からの読み）。
- 操られた人の獲得は操る人が得る（AL p.5）。Cursed Gold の Curse、The Earth's Gift の札、Silver、Gold、Will-o'-Wisp は、操る人の捨て札に行く。
- 操られた人の札の廃棄（Pooka、The Flame's Gift）は脇に置き、ターンの終わりに操られた人の捨て札に戻す（AL p.5）。
- 戻すことと The River's Gift の引く効果は、どちらもターンの終わりに起き、順番は操る人が決める（PO詳細）。先に戻せば、引く時の混ぜ直しに戻した札が入りうる。
- 操られたターンに Night で Werewolf を使うと、Hex を受けるのは操る人である。その決定は操る人自身のもので、廃棄した札は脇に置かない。Moat は操る人が自分の手札から公開する。
- 前から Deluded か Envious を持っていれば、操られたターンの Buy フェイズの始めに返し、そのターンに効く。
- トークンは受けた人に残る。Debt だけが操る人に行く（POトークン）。

### Outpost と Caravan

- Outpost のターンも1つのターンである。Night フェイズがあり、前に置いた Boon はそのターンの Clean-up で戻る。The River's Gift の1枚は、3 枚の手札を引いた後に引く（NO p.11。追加ターンの決まりは [turn-structure.md](../turn-structure.md)）。持っている Deluded か Envious は、そのターンの Buy フェイズの始めで返す。
- Caravan には、この文書の札との特別な決まりがない。Caravan の次のターンの1枚はターンの始めに引き、Hex は場の Caravan に触れない（読み）。

### Cheap と Reckless

Trait は Supply の王国の山に付くので、Druid、Werewolf、Pooka の山に付きうる。Cursed Gold と Will-o'-Wisp の山には付かない。

- Cheap（PL p.7）: その山の札のコストが、ゲームを通して 1 下がる。Druid は 1、Werewolf と Pooka は 4 になる。4 になった Werewolf と Pooka は War の対象になり、Band of Misfits と Inheritance で使える。
- Reckless（PL p.8、W無謀な）: 1回の使用で指示に2回従い、場から捨てる時は山に戻す。使用は1回なので、Reaction の公開は指示の前に1回で、2回分に効く。
  - Druid: +1 Buy と Boon の選択を2回。
  - Werewolf: Action フェイズは +3 Cards を2回、Night は Hex を2枚めくる。
  - Pooka: 廃棄の選択と引く効果を2回。
  - Way を選ぶと、指示を2回たどらない。捨てる時に山へ戻すのは同じである。
  - 置いたまま使う時は2回従う。場にないので、山には戻らない。

### 得点とゲームの終了

- State の Miserable と Twice Miserable は、終了の得点で引く（NO p.11）。
- Boon、Hex、State は「カード」でないので、持ち札の枚数に数えない（NO p.3）。Cursed Gold は持ち札の1枚で、獲得した Curse は −1 点である。
- この文書の札、Boon、Hex は、勝利点トークンを与えない。Tomb があれば、The Flame's Gift、Pooka、Locusts、War の廃棄で、廃棄したプレイヤーがトークンを得る（EM p.14）。
- Curse の山は、Cursed Gold や Plague で空になれば、終了条件の山に数える（D2 p.6）。

## エンジンのテスト

エンジンは、この文書の札の全部を動かす。テストは `engine/src/cards/nocturne/` の `pooka.rs`、`cursed_gold.rs`、`druid.rs`（Boon を含む）、`will_o_wisp.rs`、`werewolf.rs`（Hex と State を含む）にあり、Boon の山のテストは `engine/src/turn.rs` にある。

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
| Bad Omens | `bad_omens_leaves_two_coppers_on_the_deck_or_shows_the_pile` |
| Delusion と Envy は、どちらかの面を持てば何もしない | `delusion_and_envy_give_one_state_between_them` |
| Famine。戻す札がなくても混ぜる | `famine_discards_the_actions_of_three_and_shuffles_the_rest` |
| Fear は手札 5 枚から | `fear_takes_an_action_or_a_treasure_from_five_cards` |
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
