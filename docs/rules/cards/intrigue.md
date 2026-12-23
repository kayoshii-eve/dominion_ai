# Intrigue の王国カード（第2版、全26種）

Intrigue 第2版の王国カード 26 種の裁定を、カードごとに短く書く。エンジンは Harem、Duke、Mill、Courtyard、Shanty Town、Baron、Trading Post、Upgrade、Ironworks、Replace、Swindler、Wishing Well、Steward、Nobles、Minion、Torturer、Pawn、Courtier、Bridge、Mining Village の 20 種を動かす。残りの 6 種はここが実装の拠り所になる。

## 出典

主な出典は `sources/rulebooks/Intrigue~Rulebook~English~2022.pdf` とその文字起こし（以下 IN）で、ページは PDF のページ順である。札の効果の数は、IN の 4 ページ目から 6 ページ目の札の画像で確かめた。コストと種別は `data/cards/intrigue/` に従う。どの出典もリポジトリには入れない（[ADR 0007](../../adr/0007-external-sources-stay-local.md)）。

IN より後の変更は、手元に保存したドミニオン wiki のエラッタと規則の変更のページ（2019 年から 2026 年）を読んだ。Intrigue の札を名指しで変えたものはない。全部の札にかかる決まりのうち、この拡張に響くものは下の共通の決まりに入れた。Intrigue の札のページは手元にないので、各札の今の文面は IN の版を根拠にしている。Harem は名前が変わった可能性がある（[Q-0162](../open-questions.md)）。

ルールブックや他の出典が直接は述べていない読みは「読み」と書き、[未決の質問](../open-questions.md) にしたものは ID を添える。

## 準備

- 王国の山は 10 枚である。勝利点でもある Harem、Mill、Nobles と、Duke の山は、2人戦では 8 枚になる（IN p.2）。
- Supply の外の札、ランドスケープ、トークン、マットはない。
- 第1版だけの札は `data/cards/` に入れていない（`data/cards/EXCLUDED.md`）。

## 共通の決まり

獲得、廃棄、公開した札と、使った札は、どのカードでも両方に見える。手札と、見ただけの札は、持ち主（Possession のターンは操る人も）だけが知る。以下は、それ以外に気を付ける点である。

### 選択肢のある札

使う本人が選ぶのは Courtier、Lurker、Minion、Nobles、Pawn、Steward で、Torturer は相手が選ぶ。

- 選ぶのは、解決がその指示まで進んだ時である。前に書いた指示（Minion と Lurker の +1 アクション）は先に済ませる。
- 実行できない選択肢も選べる。選んだものは、できるところまで行う（IN p.2、p.6）。
- 2つ以上選ぶ Pawn は、全部を選んでから行い始める（IN p.5）。同じ選択肢は2回選べない（IN p.4、p.5）。Courtier も同じ扱いにする（読み）。
- 選んだものは、選んだ順でなく、札に並んでいる順に行う（`Allies~Rulebook~English~2023.pdf` の p.7、Elder の項が、複数を選ぶ時の順として書く）。
- Throne Room などで2回使う時は、使用ごとに選び直す。
- Allies の Elder が「選ぶ」札を使うと、別の選択肢をもう1つ選べる。Courtier は種別ごとに1つ増えるのではなく、全部で1つ増える（同 p.7）。
- 何を選んだかは相手に見える（卓では口に出して選ぶ）。エンジンは選んだ選択肢そのものを相手に示さず、行った効果だけを見せる（読み、Q-0267）。効果のない選択は区別できない。Curse の山が空で手札もない相手は、Torturer の2つのどちらを選んでも、使った側からは同じに見える。

### 獲得した札の行き先

獲得させる指示が場所を言わなければ、札はその既定の行き先に置く。ふつうは捨て札だが、Den of Sin、Ghost Town、Guardian、Night Watchman は手札である（[nocturne.md](nocturne.md) の「手札に獲得する札」）。Ironworks、Replace、Swindler、Upgrade の獲得がこれに当たる。

### 2つの種別を持つ勝利点カード

Harem は Treasure・Victory、Mill と Nobles は Action・Victory で、どんな場面でも両方の種別を持つ（IN p.2）。

| 場面 | Harem | Mill、Nobles |
| --- | --- | --- |
| 使うフェイズ | Buy フェイズ（財宝として） | Action フェイズ |
| Throne Room、Royal Carriage、Way | 使えない | 使える |
| Conspirator の数える「使った Action」 | 入らない | 入る |
| Shanty Town の「手札の Action」 | 当たらない | 当たる |
| Lurker の対象 | ならない | なる |
| Patrol | 手札に入る | 手札に入る |
| Ironworks で獲得した時 | +1 コインと +1 カード | +1 アクションと +1 カード |
| Replace で獲得した時 | 山札の上に置き、相手は Curse | 同じ |
| Courtier で公開した時 | 2つ選ぶ | 2つ選ぶ |

- どれも終了時に勝利点になる。山が空になれば、ゲーム終了の条件の「空の山」に数える。
- Inheritance を買った人の Estate は、その人のターンの間、勝利点のほかに Action と Command でもある（[adventures.md](adventures.md) の Inheritance、`Adventures~Rulebook~English~2022.pdf` の p.11）。そのため、上の表の Action の行が Estate にも当てはまる。

### このターンのコストの引き下げ

Intrigue でコストを下げるのは Bridge だけである。

- 下がるのは、場所を問わず全部の札である。Supply、手札、山札、捨て札、場、廃棄置き場の札が入る（IN p.4）。
- 使用1回につき 1 下がり、重なる。Throne Room で Bridge を使えば 2 下がる（IN p.4）。0 より下にはならない。
- 下がるのはコインだけで、Potion と Debt は変わらない（[alchemy.md](alchemy.md)、[empires.md](empires.md)）。Event などのランドスケープは札でないので下がらない（[adventures.md](adventures.md)）。
- そのターンが終わるまで続き、Bridge が場を離れても消えない（読み。場にある間の能力ではなく、使った時の効果である）。Outpost や Possession の追加ターンには持ち越さない。
- Possession のターンに使うと、そのターンの間は両方のプレイヤーの札が下がる。
- 購入の値段だけでなく、コストを見る指示の全部に効く。Ironworks の上限、Upgrade、Replace、Swindler の比較がそうである。
- Plunder の Cheap の引き下げと足し合わせる。

### 名前を言う

名前を言うのは Wishing Well である。

- 言うのは札の名前で、種別ではない（IN p.6）。名前は完全に一致しないと当たらない（`Dark_Ages~Rulebook~English~2020.pdf` の p.8、Mystic）。混ざった山の札は、山の名前ではなく1枚ずつの名前を言う。
- Supply にない札や、その対局に使っていない札の名前も言ってよい（`Cornucopia_&_Guilds~Rulebook~English~2024.pdf` の p.6、Journeyman。同じ Mystic の項も Supply にない名前を認める）。
- 言った名前は両方が知る。
- エンジンの手は、その対局にある札の名前だけでよいと読む。対局にない名前は当たらないので、結果は外れる名前を言うのと同じである。

### 札を相手に渡す

札を渡すのは Masquerade である。

- 手札のあるプレイヤーは全員、次の手札のあるプレイヤー（左側）に渡す1枚を、同時に裏向きで選ぶ。選び終えてから一斉に動かす（IN p.5）。後に選ぶ側は、相手の選択を見てから選ぶことはできない。
- 手札のないプレイヤーは、渡しも受け取りもしない（IN p.5）。2人戦では、どちらかの手札が空なら何も動かない（読み）。
- 渡すことは、獲得でも、廃棄でも、捨てることでもない。獲得で働く効果（Trader など）も、廃棄で働く効果も起きない（IN p.5）。
- 受け取った札は受け取った人の札になり、終了時はその人の札として数える。
- 2人戦では、渡した2枚を両方が知る。自分が渡した札は相手の手札にあり、受け取った札は相手が知っているからである。
- Attack ではないので、Moat などの反応の窓は開かない（IN p.5）。
- Possession のターンは、操る人が操られた人の渡す札も自分の渡す札も選ぶ。渡すことは獲得でも廃棄でもないので、操られた人の札はそのまま移り、戻らない（Possession のページ、2026-11-14 の版）。

### 山札を公開して戻す、山札に置く

- 公開した札は、手札に移すか戻すまで山札の札で、両方が見る。枚数が足りなければ、残りの札を上にしたまま捨て札を混ぜて下に置き、それでも足りなければある分だけ行う（[turn-structure.md](../turn-structure.md) の D1）。
- 公開した札を好きな順で戻す時（Patrol）、順は使った人が決める。相手は戻った札の種類と枚数を知るが、順は知らない（読み）。Possession のターンは順を操る人が決め、持ち主と操る人の両方が知る。
- 手札の札を山札に置くだけの指示（Courtyard、Secret Passage）は、山札が空でもシャッフルを起こさない。置いた札が山札の全部になる（IN p.6、[turn-structure.md](../turn-structure.md) の D3）。

### Attack と反応

- この拡張の Attack は Minion、Replace、Swindler、Torturer である。反応の窓は使用ごとに、札の指示より前に開く（IN p.5、[turn-structure.md](../turn-structure.md)、Q-0013）。
- Moat を見せた相手は、自分に当たる部分を受けない。使った人の取り分（引く、コイン、アクション）は起きる（[dominion.md](dominion.md) の Moat）。
- Diplomat は、身を守らずに手札を入れ替える Reaction である（下の Diplomat）。

### 場に出さずに使う札、Royal Carriage、追加ターン

この拡張に Duration と Command の札はない。Action の札は次の表の範囲で、置いたまま使う札の対象になる（条件は [dark_ages.md](dark_ages.md)、[empires.md](empires.md)、[adventures.md](adventures.md)、[menagerie.md](menagerie.md)）。コストは何も下げていない時の値である。

| 使う側 | 選べる Intrigue の札 |
| --- | --- |
| Way of the Mouse の脇の札（2、3 コイン） | Courtyard、Lurker、Pawn、Masquerade、Shanty Town、Steward、Swindler、Wishing Well |
| Band of Misfits、Inheritance の脇の札（4 コイン以下） | 上の8種と Baron、Bridge、Conspirator、Diplomat、Ironworks、Mill、Mining Village、Secret Passage |
| Overlord（5 コイン以下） | 上の16種と Courtier、Minion、Patrol、Replace、Torturer、Trading Post、Upgrade |

- コストが下がっていれば、Overlord は Nobles（6）も選べ、Inheritance は購入した時のコストで選ぶので 5 コインの札も脇に置ける（Inheritance のページ）。Band of Misfits は自分より安い札を選ぶので、Bridge の引き下げが4回までなら選べる札は変わらない。5回以上で Band of Misfits が 0 コインになると、選べる札がなくなる（Band of Misfits のページ、2026-12-07 の版）。
- Harem と Duke は Action でないので、どれにも使えない。
- この拡張で自分を動かす指示があるのは Mining Village だけで、置いたまま使う時はその廃棄が失敗する。
- Royal Carriage は、解決を終えて場に残っている Action を使い直す。自分を廃棄した Mining Village の後は呼べない。
- Outpost や Possession の追加ターンには、Bridge の引き下げも、Conspirator の数える回数も持ち越さない。

### Possession のターン

決定は操る人が行う。獲得と廃棄の扱いは [alchemy.md](alchemy.md) にあり、この拡張では次のようになる。

- 操られた人の獲得は、操る人の獲得になる。置き場所は指示が言う所ではなく、その札の既定の行き先（上の「獲得した札の行き先」）である（Possession のページ）。
- 操られた人は獲得していないので、獲得した札を見る後の指示は起きない。Ironworks の種別ごとの取り分と、Replace の山札の上に置くことと Curse がそうである（同じページ）。
- 操られた人が自分の札を廃棄すると、脇に置かれてターンの後に戻る。Lurker が Supply から廃棄した札と、Swindler で相手が廃棄した札は、操られた人の札でないので戻らない（同じページ）。

## カード

- **Baron**（コスト 4、Action、IN p.4）: +1 購入。手札の Estate を1枚捨ててもよく、捨てれば +4 コイン。捨てなかった時は、Estate を1枚獲得する（必須）。
  - 手札に Estate があっても捨てないで獲得を選べる。手札に Estate がなければ獲得だけになる。
  - 獲得した Estate は捨て札に置くので、同じ使用では捨てられない。Estate の山が空なら何も獲得しない。
  - 捨てた Estate と獲得した Estate は両方に見える。
- **Bridge**（コスト 4、Action、IN p.4）: +1 購入、+1 コイン。このターンの間、全部の札のコストが 1 下がる（上の「このターンのコストの引き下げ」）。
- **Conspirator**（コスト 4、Action、IN p.4）: +2 コイン。このターンに使った Action が、この使用を含めて3回以上なら、+1 カードと +1 アクションも得る。
  - 数えるのは場の札の数ではなく、使用の回数である。ターンの最初に Throne Room で Conspirator を使うと、1回目は2回目の Action なので +2 コインだけ、2回目は3回目の Action なので引きとアクションも得る（IN p.4）。
  - Band of Misfits、Overlord、Inheritance の Estate は、その札自身の使用と、選んだ札の使用で2回に数える（Band of Misfits と Inheritance のページ、2026-12-07 と 2026-12-09 の版。Overlord は同じ仕組みからの読み）。
  - Way of the Mouse も、Way に使った札の使用と、脇の札の使用で2回に数える（[menagerie.md](menagerie.md) の Way of the Mouse、読み）。
  - Action の札なら、Action フェイズでないフェイズに使ったものも数える。Way を使った使用も Action の使用なので数える（読み）。
  - 条件はその使用を解決する時に1回だけ見る。後で3回になっても遡らない。
- **Courtier**（コスト 5、Action、IN p.4）: 手札の札を1枚公開し、その札の種別の数だけ、次の4つから違うものを選ぶ。+1 アクション、+1 購入、+3 コイン、Gold を1枚獲得（捨て札へ）。
  - 公開は必須で、どの札でもよい。札は手札に残る。手札がなければ何も起きない。
  - 種別は札の下の行の語を全部数える（Action、Attack、Reaction、Treasure、Victory、Curse、Duration、Command など）。Copper は1つ、Mill は2つである。選択肢は4つなので、4つを超えては選べない。
  - Inheritance を買った人のターンの Estate は、Victory、Action、Command の3つである。
  - Gold の山が空でも Gold を選べて、何も得ない。
- **Courtyard**（コスト 2、Action、IN p.4）: +3 カード。その後、手札の札を1枚、山札の上に置く（必須）。今引いた札でなくてもよい（IN p.4）。
  - 引いた後も手札がなければ、何も置かない。
  - 相手には1枚置いたことだけが分かり、どの札かは分からない。Possession のターンは操る人も分かる。
- **Diplomat**（コスト 4、Action・Reaction、IN p.4）: 使うと +2 カード。引いた後の手札が 5 枚以下なら +2 アクション。
  - 手札5枚から使うと、4枚になってから2枚引いて6枚になるので、アクションは増えない（IN p.4）。
  - 反応: 他のプレイヤーが Attack を使った時、その効果の前に、手札が 5 枚以上なら手札から公開してよい。公開したら2枚引き、その後で3枚捨てる（必須）。捨てる3枚に Diplomat を入れてもよい。Attack は防がない。
  - 済んだ後も手札が 5 枚以上なら、同じ Diplomat でも別の Diplomat でも、もう一度公開できる。公開は1枚ずつである（IN p.4）。そのため [turn-structure.md](../turn-structure.md) の W4（1つの窓で種類ごとに1回）から外す必要がある。
  - Moat は Diplomat の前でも後でも見せられる。Diplomat で引いた Moat も使える（IN p.4）。
  - 反応で手札が4枚になった相手は、手札5枚以上の相手を狙う Minion の捨て直しを受けない。
  - 公開した Diplomat、引いた枚数、捨てた枚数と捨て札の一番上が相手に見える（Q-0009）。
- **Duke**（コスト 5、Victory、IN p.4）: 終了時、持っている Duchy 1枚につき 1 勝利点。山札、手札、捨て札、場、脇、マットの全部の Duchy を数え、Duke が何枚あってもそれぞれがこの点を持つ。山は2人戦で 8 枚。
- **Harem**（コスト 6、Treasure・Victory、IN p.5）: Buy フェイズに財宝として出し、+2 コイン。終了時は 2 勝利点。山は2人戦で 8 枚。
  - Action ではないので、Throne Room や Way の対象にならない。財宝を扱う札（Counterfeit、Mine など）の対象になる。
- **Ironworks**（コスト 4、Action、IN p.5）: Supply からコスト 4 以下の札を1枚獲得する（必須）。獲得した札の種別ごとに、Action なら +1 アクション、Treasure なら +1 コイン、Victory なら +1 カードを得る。
  - 2つの種別を持つ札は両方を得る。Mill なら +1 アクションと +1 カードである（IN p.5）。
  - 獲得とその獲得で働く効果を先に済ませ、その後で得る。獲得した札がほかの効果で動いても、種別で得るものは変わらない（読み）。
  - 上限は今のコストで見る。Bridge を使うと Duchy が 4 になって取れる（IN p.4）。
  - 獲得できる札がないか、獲得しなかった時は何も得ない。Curse を獲得しても何も得ない。
  - 操られた人が使うと、獲得は操る人のもので、何も得ない（Possession のページ）。
  - Inheritance の Estate を自分のターンに獲得すると、+1 アクションと +1 カードを得る（Inheritance のページ）。
- **Lurker**（コスト 2、Action、IN p.5）: +1 アクション。次の1つを選ぶ。Supply の Action を1枚廃棄する。または、廃棄置き場の Action を1枚獲得して捨て札に置く。
  - ほかの種別を併せ持つ Action も対象になる。Nobles はどちらにもできる（IN p.5）。
  - 対象のない方も選べて、何も起きない。対象があれば必須である。
  - Supply から廃棄できるのは山の一番上の札だけである。分割の山や Knights の山では、一番上が Action でなければ選べない。Supply の外の山は選べない。
  - 廃棄した人は Lurker の使用者である。廃棄で働く能力、手札の Reaction（Market Square）、Tomb は使用者に働く（[dark_ages.md](dark_ages.md)、[empires.md](empires.md)）。
  - 廃棄で山が空になれば、ゲーム終了の条件に数える。
  - 廃棄置き場の Action は、Supply の外から来た札も獲得できる（`Cornucopia_&_Guilds~Rulebook~English~2024.pdf` の p.8 の Rewards、[nocturne.md](nocturne.md) の Zombie）。獲得なので、獲得で働く効果が起きる。
  - 自分のターンに Estate が Action になる人は、Estate を Supply から廃棄することも、廃棄置き場から獲得することもできる（読み）。
  - どの札を廃棄し、獲得したかは両方に見える。
- **Masquerade**（コスト 3、Action、IN p.5）: +2 カード。その後、札を渡す（上の「札を相手に渡す」）。最後に、使った人は手札を1枚廃棄してもよい。
  - 廃棄するのは使った人だけで、受け取った札も廃棄できる。
  - 引く札がなくて手札が空なら、誰も渡さない。相手の手札だけが空でも同じである。
  - Throne Room で使うと全部を2回行う。渡した札が2回目に戻ることがある。
- **Mill**（コスト 4、Action・Victory、IN p.5）: +1 カード、+1 アクション。手札を2枚捨ててもよく、実際に2枚捨てたら +2 コイン。終了時は 1 勝利点。山は2人戦で 8 枚。
  - 手札が1枚の時も捨てることを選べるが、コインは得ない（IN p.5）。2枚以上ある時は、2枚捨てるか、1枚も捨てないかである。
  - 2枚を一度に捨てるので、相手には枚数と一番上の1枚が見える（Q-0009）。
- **Mining Village**（コスト 4、Action、IN p.5）: +1 カード、+2 アクション。その直後に限り、この札を廃棄してもよく、廃棄したら +2 コイン。
  - 後から廃棄することはできない（IN p.5）。
  - Throne Room で使うと、廃棄は1回しかできず、+2 コインも1回である（IN p.5）。1回目に廃棄しなければ、2回目にできる。廃棄した後の2回目も、引きとアクションは得る。
  - Band of Misfits、Overlord、Inheritance が置いたまま使うと廃棄できず、コインはない（Band of Misfits のページ）。
  - 操られた人が廃棄すると、札はターンの後に戻る。廃棄は起きたので +2 コインは得る。
- **Minion**（コスト 5、Action・Attack、IN p.5）: +1 アクション。次の1つを選ぶ。+2 コイン。または、自分の手札を全部捨てて +4 カードし、手札が 5 枚以上の他のプレイヤーは全員、手札を捨てて4枚引く。
  - 反応は選ぶ前に済ませる（IN p.5）。コインを選んでも Attack の使用なので、反応の窓は開く。
  - 自分の捨てと引きを先に行い、その後で相手が行う。5枚以上かどうかは、その時の手札で見る。
  - Moat を見せた相手は、捨ても引きもしない（IN p.5）。使った人の捨てと引きは起きる。
  - 手札が空でも2つ目を選べる。
  - 捨てた側は、枚数と捨て札の一番上の1枚が相手に見える（Q-0009）。捨てで働く効果は、捨てたプレイヤーに起きる。
- **Nobles**（コスト 6、Action・Victory、IN p.5）: +3 カードか、+2 アクションのどちらかを選ぶ。終了時は 2 勝利点。山は2人戦で 8 枚。
- **Patrol**（コスト 5、Action、IN p.5）: +3 カード。その後、山札の上の4枚を公開し、勝利点の札と Curse を全部手札に入れ（必須）、残りを好きな順で山札の上に戻す。
  - 2つの種別を持つ勝利点の札（Harem、Mill、Nobles など）も手札に入れる。Inheritance の Estate も勝利点の札である。
  - 4枚に足りなければ、ある分を公開する。3枚引く分と合わせて、足りない時は捨て札を混ぜる。
  - 公開した札は両方が見る。戻す順は使った人だけが知る。Possession のターンは操る人が決め、持ち主と操る人の両方が知る。
- **Pawn**（コスト 2、Action、IN p.5）: 次の4つから違う2つを選ぶ。+1 カード、+1 アクション、+1 購入、+1 コイン。2つを決めてから、この並びの順に行う。
- **Replace**（コスト 5、Action・Attack、IN p.5、p.6）: 手札を1枚廃棄し、そのコストより 2 コインまで高い札を Supply から1枚獲得する（どちらも必須）。獲得した札が Action か Treasure なら山札の上に置き、Victory なら他のプレイヤーは Curse を1枚ずつ獲得する。
  - 手札が空なら何も廃棄せず、何も獲得しない。範囲に札がなければ獲得しない。
  - 廃棄で働く効果を済ませてから獲得する。コストは廃棄した後の今の値で比べる（2025 年 2 月のエラッタのページ、2026-01-24 の版の儀式の説明が、廃棄した札のコストを見る効果の扱いとして書く）。Potion と Debt の比べ方は [alchemy.md](alchemy.md) と [empires.md](empires.md) にある。
  - Harem、Mill、Nobles を獲得すると、山札の上に置き、相手は Curse も獲得する（IN p.6）。
  - 獲得で働く効果で別の札が上に重なっても、捨て札から探して山札の上に置く（2019 年の規則の変更のページ、2025-02-24 の版）。獲得した札が廃棄などで捨て札を離れていれば置けないが、Victory なら Curse の獲得は起きる（読み）。
  - Attack の反応の窓は、勝利点の札を獲得するかによらず開く。Moat を見せた相手は Curse を獲得しない。Curse の山が空なら何もない。
  - Possession のターンに操られた人が使うと、獲得は操る人のもので、山札の上に置かず、Curse の獲得も起きない（Possession のページの、獲得した札を見る効果は起きないという規則）。
- **Secret Passage**（コスト 4、Action、IN p.6）: +2 カード、+1 アクション。その後、手札の札を1枚、山札の好きな位置に入れる（必須）。
  - 今引いた札でもほかの札でもよい。山札が n 枚なら、一番上から一番下まで n+1 か所を選べる。山札が空なら、その札が山札の全部になる。
  - 捨て札はシャッフルしない。一番下に入れた札も、後で混ぜる捨て札より上にある。
  - 引いた後も手札がなければ、何も入れない。
  - どの札を入れたかは相手に見えない（Possession のターンの操る人には見える）。入れた位置は両方が知ると読む（[Q-0160](../open-questions.md)）。
- **Shanty Town**（コスト 3、Action、IN p.6）: +2 アクション。手札を公開し、Action の札がなければ +2 カード。
  - 公開は、Action があっても必須である。手札の全部が両方に見える。
  - Mill と Nobles は Action である（IN p.6）。自分のターンに Action になる Estate も当たる。
  - 手札が空なら Action はないので、2枚引く。
- **Steward**（コスト 3、Action、IN p.6）: 次の1つを選ぶ。+2 カード。+2 コイン。手札を2枚廃棄する。
  - 廃棄を選んだ時、手札が2枚以上なら必ず2枚、1枚ならその1枚を廃棄する（IN p.6）。空でも選べる。
  - 2枚は一度に廃棄し、その後で廃棄の効果を解決する（[turn-structure.md](../turn-structure.md)）。
- **Swindler**（コスト 3、Action・Attack、IN p.6）: +2 コイン。他のプレイヤーは山札の一番上を廃棄し、使った人が選んだ同じコストの札を Supply から獲得する。
  - 山札が空なら捨て札を混ぜる。札が1枚もなければ何も起きない。
  - 同じコストとは、今のコストがコイン、Potion、Debt の全部で等しいことである（[alchemy.md](alchemy.md)、[empires.md](empires.md)）。廃棄で働く効果を済ませてから選ぶ。
  - 同じ名前の札を返してもよい（IN p.6）。同じコストの札があれば選ぶのは必須で、なければ何も獲得しない。
  - 廃棄で働く効果も獲得で働く効果も、攻撃された側に起きる。多人数なら左隣から順に行う。
  - Moat を見せた相手は廃棄も獲得もしない。使った人の +2 コインは起きる。
  - 操られた人が使うと、当たるのは操る人で、渡す札も操る人が選ぶ。
  - 廃棄した札と獲得した札は両方に見える。
- **Torturer**（コスト 5、Action・Attack、IN p.6）: +3 カード。その後、他のプレイヤーは次の1つを自分で選ぶ。手札を2枚捨てる。または、Curse を1枚手札に獲得する。
  - できない方も選べる（IN p.6）。Curse の山が空で獲得を選べば何もない。手札が1枚ならそれを捨て、0枚なら何も捨てない。
  - 多人数なら左隣から順に、1人ずつ選んで解決する（IN p.6）。
  - Moat を見せた相手は選ばない。
  - 捨てた側は枚数と一番上の1枚が見える（Q-0009）。Curse の獲得は公開である。
- **Trading Post**（コスト 5、Action、IN p.6）: 手札を2枚廃棄する（できるだけ多く、必須）。2枚廃棄したら、Silver を1枚手札に獲得する。
  - 手札が1枚ならそれを廃棄して終わり、0枚なら何も起きない（IN p.6）。
  - Silver の山が空なら獲得しない。手札に来た Silver は、そのターンの Buy フェイズに出せる。
  - 操られた人が使うと、Silver は操る人の捨て札に行く。
- **Upgrade**（コスト 5、Action、IN p.6）: +1 カード、+1 アクション。手札を1枚廃棄し、そのコストよりちょうど 1 コイン高い札を Supply から獲得する（どちらも必須）。
  - 手札が空なら何もしない。ちょうどの値の札がなければ、廃棄だけして何も獲得しない（IN p.6）。
  - Potion と Debt は廃棄した札と同じでなければならない（[alchemy.md](alchemy.md)、[empires.md](empires.md)）。コストは Replace と同じく廃棄した後の値で比べる。
  - Bridge を1回使ったターンは、Copper（0）から Estate（1）を獲得できる（IN p.4）。
- **Wishing Well**（コスト 3、Action、IN p.6）: +1 カード、+1 アクション。札の名前を1つ言い（上の「名前を言う」）、山札の一番上を公開する。名前が同じなら手札に入れ、違えば山札の上に残す。
  - 名前を言うのは公開の前で、言うことは必須である。
  - 山札が空なら捨て札を混ぜる。札が1枚もなければ公開しない。
  - 公開した札は両方が見る。残った札は、両方が山札の一番上の札を知っている状態になる。
