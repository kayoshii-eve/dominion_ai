# Cornucopia と Guilds の札（第2版、全32種）

2人戦の対局に入る札を全部扱う。王国の札 26 種（Cornucopia 13 種、Guilds 13 種）と、Joust が配る Reward 6 種である。カードをまたぐ決まりを先に書き、次に札ごとに書く。エンジンが動かす札はこの中にまだない。コストと種別は `data/cards/cornucopia/` と `data/cards/guilds/` による。コストの後の「+」は過払いができる印、「*」は購入できない印である。

出典は `CornucopiaGuilds-2024`（`sources/rulebooks/` の、この2拡張の 2024 年の版の英語ルールブック）で、「p.N」はその PDF の N ページ目である。効果のコインの数は文字起こしに欠けるので、ページの画像で読んだ。ルールブックにない規則の変更は、ユーザーが提供したか統括が取得した日本語のドミニオン wiki の 2022 年版エラッタのページ（2026-05-06 の版。以下「2022 年のエラッタのページ」）による。どれもリポジトリには入れない。カードの文面は写さず、私たちの言葉で書いた。出典で決まらない読みは「読み」と書き、[未決の質問](../open-questions.md) にしたものは ID を添える。

初版の王国の札 8 種と Prize は、第2版で差し替えられた（p.1）。`data/cards/` は差し替えられた札を持たず、実装しない（[ADR 0006](../../adr/0006-current-cards-only.md)）。このうち手元の出典に名前があるのは、Masterpiece、Doctor、Prize の Princess（2022 年のエラッタのページ）と Horse Traders（p.8 の反応の例）である。残りの名前は出典で確かめていないので書かない。

## 共通の決まり

### 2人戦の準備

| 条件 | 加えるもの | 出典 |
|---|---|---|
| Young Witch がある | 王国にない 2 か 3 コインの王国の札の山を1つ、Supply に足す（Bane の山） | p.2 |
| Ferryman がある | 使っていない 3 か 4 コインの王国の札の山を1つ、Supply の外に置く | p.2、p.5 |
| Joust がある | Reward 6 種を1枚ずつ、Supply の外に置く（3人以上は2枚ずつ） | p.2 |
| Baker がある | 各プレイヤーは Coffers 1 で始める | p.2、p.4 |
| Fairgrounds がある | Fairgrounds の山は 8 枚（3人以上は 12 枚） | p.4 |

- Bane と Ferryman の山の選び方は自由である（p.2）。足した札が要る準備（Heirloom、サプライの外の山、Bane の山、開始時のトークンなど）も行う（p.2）。例えば Ferryman の山が Young Witch なら Bane の山が要り、Urchin なら Mercenary の山が要る。
- 「2 か 3」「3 か 4」は印刷されたコストで見る。「+」の印はコストを変えないので、2+ や 3+ の札も選べる（p.3 は Infirmary を Ferryman の山の例にする）。Potion か Debt のあるコストは、これらの値に一致しないと読む（[未決の質問](../open-questions.md) Q-0008 の回答の、部分ごとの比べ方）。
- 2つの山は別の札である。Bane は王国にない札から、Ferryman は使っていない札から選ぶ。

### Coffers

- 「+1 Coffers」は、自分の Coffers にトークンを1つ置く（p.3）。自分のターンならいつでも、好きな数を取り除いて、1つにつき +1 コインを得る（p.3）。相手のターンには使えない。
- トークンに数の上限はなく、ほかのマットや他のプレイヤーから移ることもない（p.3）。
- Coffers の数は両方に見える（読み: トークンは自分の前のマットに置く部品である）。
- 「いつでも」は、購入した後も、アクションフェイズも含む。コインは、Debt の返済や、後の購入や、Coffers を読む効果の前後で結果を変える。p.3 の例では、購入する札を決める前にトークンを1つ取り除き、そのコインで過払いをする。どの決定で取り除く手を出すかは Q-0181 にした。
- Butcher のようにトークンを取り除くことを求める札は、取り除いてもコインを得ない（p.4）。
- Possession のターンに操られた人が得る Coffers は、操られた人のものである（[alchemy.md](alchemy.md) の、獲得と Debt だけが操る人に回る決まり）。そのターンに操られた人の Coffers を使う決定は、操る人がする。

### 過払い

Stonemason（2+）、Herald（4+）、Farrier（2+）、Infirmary（3+）の4種が持つ。

- 購入する時にだけ、コストより多く払える。ほかの方法の獲得では払えない（p.3）。
- 払うかどうかと額は、購入する時に決める（p.3）。払わないこともできる。0 の過払いはない（p.3）。過払いの効果は、その札を獲得した時の効果で、獲得した時に働くほかの効果と同じ時点に並び、順は獲得した人が選ぶ（p.3、2022 年のエラッタのページ）。
- 過払いの額は、払った額からその時のコストを引いた値である。コストが下がっていれば、払える額が同じなら過払いが増える。ただし下がったことで1あたりの効果が安くなることはない。p.3 の例では、Renown 2枚で Farrier が 0 になった時に 5 コインを払うと、+5 枚である。
- Potion を過払いに入れられる。意味があるのは Stonemason だけである（p.3）。
- Debt は過払いにできない（p.3）。
- 「+」の札のコストは、ほかの全部の目的では印刷された値である（p.3）。
- Coffers から得たコインも過払いに使える（p.3 の例）。財宝は何かを購入した後には出せないので、払うコインは購入の前に用意する（[turn-structure.md](../turn-structure.md) の手順 5）。
- 過払いの効果は、獲得した札を別の効果が先に動かしても働く（読み: 効果は獲得で決まり、札の場所を条件にしない）。
- Possession のターンは Q-0182。

### 名前の違う札

Carnival、Fairgrounds、Horn of Plenty、Hunting Party、Menagerie、Shop、Housecarl は、種別でなく名前で数えるか比べる。Copper と Silver は別の名前である（p.7）。分割された山、Ruins、Knights、Reward の札は、1種ずつが別の名前である（[dark_ages.md](dark_ages.md)）。エンジンでは札の種類（`CardId`）が名前にあたる。

### Supply の外の山

- Reward と Ferryman の山は Supply にない（p.2）。購入できず、Supply から獲得する効果（Horn of Plenty、Jester の写し、Stonemason、Remake など）は届かない（p.5、p.8）。Reward は Joust だけが、Ferryman の山は Ferryman の獲得だけが配る。
- 空になっても、ゲームの終わりの空の山に数えない（p.8 は Reward について書く。Ferryman の山は Supply の山でないので同じである）。
- 廃棄した Reward は廃棄置き場に行き、山に戻らない。廃棄置き場からは、条件の合う効果（Lurker など）で獲得できる（p.8）。
- Reward のコストの表示は 0* で、コストを読む効果には 0 コインの札である。

### 公開して調べる札

Advisor、Carnival、Hunting Party、Journeyman、Herald は山札から公開し、Menagerie と Hunting Party は手札も公開する。公開した札は両方が知るので、後でまとめて捨てても、相手は何が捨てられたかを知る（一番上だけが見える Q-0009 の決まりは、公開していない札の話である）。途中で山札がなくなれば、公開中の札を混ぜずに捨て札をシャッフルして続ける。

### ほかの拡張の札との関係

- Throne Room、Royal Carriage、Moat と反応の一般の決まりは [dominion.md](dominion.md)、[adventures.md](adventures.md)、[turn-structure.md](../turn-structure.md) にある。この2拡張に Duration の札はない。
- 札を場に出さずに使う手段で使える Action は次のとおりである（条件は [dark_ages.md](dark_ages.md)、[empires.md](empires.md)、[adventures.md](adventures.md)、[menagerie.md](menagerie.md)）。どれも、使う指示の中で自分自身を動かさないので、札によって失敗する部分はない。
  - Band of Misfits と Inheritance の Estate（コスト 4 以下）: Advisor、Candlestick Maker、Farmhands、Farrier、Hamlet、Herald、Infirmary、Menagerie、Plaza、Remake、Shop、Stonemason、Young Witch。
  - Overlord（コスト 5 以下）: 上の全部と、Baker、Butcher、Carnival、Ferryman、Footpad、Hunting Party、Jester、Journeyman、Joust、Merchant Guild、Soothsayer。
  - Way of the Mouse の脇の札（王国にない 2 か 3 コインの Action）: Candlestick Maker、Farrier、Hamlet、Infirmary、Menagerie、Shop、Stonemason。
- Possession のターンは、獲得が操る人に回る（[alchemy.md](alchemy.md)）。札の「左隣のプレイヤー」（Advisor）は、2人戦の操られた人にとって操る人である。

## 王国の札

- **Advisor**（コスト 4、Action、p.4）: +1 アクション。山札の上 3 枚を公開し、左隣のプレイヤー（2人戦では相手）がその中の1枚を選んで（必須）、それを捨て、残りを手札に加える。
  - 3 枚に足りなければ、ある分を公開して同じことをする。1 枚なら、それを選んで捨てるので手札は増えない。0 枚なら何もしない。
  - 決定するのは相手である。Attack でないので、Moat は使えない。どの札が手札に入ったかは両方が知る。
- **Baker**（コスト 5、Action、p.2、p.4）: 1 枚引き、+1 アクション、+1 Coffers。
  - 準備で各プレイヤーが Coffers 1 を持つ。1 回だけで、王国にある Baker の枚数や使用によらない。
- **Butcher**（コスト 5、Action、p.4、p.3 の例）: +2 Coffers。次に、手札から1枚を廃棄してよい。廃棄したら、Coffers を好きな数（0 も可）取り除き、廃棄した札のコストに取り除いた数のコインを足した額以下の札を Supply から1枚獲得する（当てはまる札があれば必須）。
  - 順は、廃棄する札の決定、廃棄（廃棄で働く効果を解決する）、取り除く数の決定、獲得である（数を廃棄の後に決めるのは読み）。
  - 今もらった 2 つも取り除ける。取り除いてもコインは得ない（p.4）。廃棄しなければ、取り除く手はない（読み: 取り除くことは獲得の上限を上げるためだけにある）。
  - 廃棄した札のコストは廃棄した時の値で、Potion と Debt の部分はそのまま上限に入る。コインだけが増える。
  - 手札がなければ +2 Coffers だけである。
- **Candlestick Maker**（コスト 2、Action、p.4）: +1 アクション、+1 購入、+1 Coffers。
- **Carnival**（コスト 5、Action、p.4）: 山札の上 4 枚を公開し、名前ごとに1枚ずつ手札に加え、残りを一度に捨てる。決定はない。4 枚に足りなければ、ある分で行う。
- **Fairgrounds**（コスト 6、Victory、p.4）: ゲームの終わりに、自分の札全部の中の名前の数を 5 で割った商（切り捨て）の 2 倍の点である。名前が 4 種以下なら 0 点、5 種から 9 種で 2 点になる。
  - 数えるのは、手札、山札、捨て札、場、脇、マットの全部の自分の札である。Bane、Reward、Ferryman の山の札、Heirloom も名前に数える。
  - 2人戦の山は 8 枚である。
- **Farmhands**（コスト 4、Action、p.4）: 1 枚引き、+2 アクション。
  - これを獲得した時、手札の Action か財宝を1枚、表向きに脇に置いてよい（任意）。置いたら、自分の次のターンの始めに必ず使う。アクションは使わない（p.4）。
  - 働くのは獲得の仕方と誰のターンかを問わず、獲得した人が自分の手札から置く。獲得した Farmhands 自身が手札に入ったのなら、それを置くこともできる（読み）。
  - Farmhands は Duration でないので、使った Farmhands はそのターンの Clean-up で捨てる。脇の札は終了時に持ち主の札として数える。脇の札が Duration なら、使った後はその Duration の決まりで場に残る。
  - 次のターンの始めのほかの効果との順は持ち主が選ぶ。2 枚以上置いていれば、1 枚ずつ順を選ぶ。財宝を使えば、そのコインはそのターンで使える。
  - Footpad のある対局で Action フェイズに獲得すると、1 枚引くことと脇に置くことの順を獲得した人が選ぶので、引いた札を置ける。
  - Possession のターンに操られた人がこれを買うと、獲得するのは操る人で、脇に置くのも操る人（自分の手札から、自分の次のターン）である（[alchemy.md](alchemy.md) の、獲得で働く効果は操る人のもの）。
- **Farrier**（コスト 2+、Action、p.3、p.5）: 1 枚引き、+1 アクション、+1 購入。
  - 過払い: このターンの終わり、次の手札を引いた後で、過払いの 1 コインにつき 1 枚引く（[turn-structure.md](../turn-structure.md) の手順 10.5 の窓）。Potion の分は数えない。複数の Farrier の分は足される。
  - 過払いなしの獲得では何もない（p.5）。
- **Ferryman**（コスト 5、Action、p.2、p.5）: 2 枚引き、+1 アクション。その後、手札から1枚を捨てる（手札があれば必須。引いた札でもよい）。
  - 準備の山の札は、Ferryman を獲得することでだけ手に入る（p.5）。Ferryman を獲得した時（仕方を問わない）、その山の一番上を1枚獲得する（必須。空なら何もない）。分割された山なら、上に出ている札が順に出る（p.5）。
  - この追加の獲得も獲得である。Farmhands の獲得時効果や Footpad の引き、Buy フェイズなら Merchant Guild の数に入る。過払いは付かない（購入でない）。
  - Possession のターンに操られた人が Ferryman を買うと、Ferryman も追加の札も操る人が得る（読み: 獲得した時の効果は操る人のもの）。
- **Footpad**（コスト 5、Action・Attack、p.2、p.5）: +2 Coffers。他のプレイヤーは手札が 3 枚になるまで捨てる（Militia と同じ形で、捨てる札は本人が選ぶ）。
  - Footpad が王国にある対局では、誰も Footpad を持っていなくても、Action フェイズに札を獲得したプレイヤーは 1 枚引く（必須）。Buy フェイズと Clean-up の獲得では引かない。
  - この引きは Footpad の枚数で増えず、Attack の部分でもないので Moat で止まらない。獲得で働くほかの効果との順は獲得した人が選ぶ。
  - 相手のターンの獲得と、ターンの始めの獲得の扱いは Q-0180。
- **Hamlet**（コスト 2、Action、p.5）: 1 枚引き、+1 アクション。次に、手札を1枚捨ててアクションを1つ足してよい。その後、手札を1枚捨てて購入を1つ足してよい。
  - どちらも別々に任意で、捨てた時だけ得る。順はこのとおりで、それぞれ1回だけである。
  - 2 回の捨ては別々なので、相手は2枚とも知る。手札がなければ何もない。
