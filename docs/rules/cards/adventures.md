# Adventures のカード（全部）

2人戦の対局に入る Adventures の札を全部扱う。王国カード 30 種、2系統の Traveller とサプライの外の山、Event 20 種である。カードをまたぐ決まりを先に書き、次に札ごとに書く。エンジンにあるのは Ratcatcher、Royal Carriage、Inheritance、Treasure Trove、Artificer、Magpie、Trade、Dungeon、Amulet、Guide、Transmogrify、Distant Lands、Miser、Coin of the Realm、Lost City、Port、Travelling Fair で、ほかの札はまだない。カードの文面は写さない。コストと種別は `data/cards/adventures/` による。

主な出典は手元の Adventures のルールブック（2015 年の版、以下 AD）で、`AD p.N` は印刷されたページである。効果のコインの数は文字起こしに欠けるので、ページの画像で読んだ。AD より後のエラッタは、ユーザーが 2026-12-17 に提供した日本語のドミニオン wiki のページが今の規則である（[ADR 0006](../../adr/0006-current-edition-only.md)）。ページはリポジトリに入れない。E22 は `sources/wiki-jp/errata_2022.txt`、E23 は `sources/wiki-jp/errata_2023_extra_turns.txt` を指す。AD の Inheritance は 2019 年、2022 年、2025 年 2 月のエラッタの前の規則で、Estate が受け継いだ札の能力と種別を得る。今は、Estate が受け継いだ札を脇に置いたまま使う。AD より後に文面が変わった札は、その札の項に出典を書く。何も書かない札は AD の文面に拠る。2022 年の版（`sources/rulebooks/text/Adventures~Rulebook~English~2022.txt`、以下 AD22）を AD と読み比べて見つけた規則の違いは、手札が何枚かになるまで引く時の -1 Card のトークン、山札も捨て札もない時の Giant、Plan と廃棄のトークン、Haunted Woods、Swamp Hag、Messenger、Port、Bridge Troll、Storyteller、Inheritance、Bonfire で、どれもこの文書は後の規則を書いている。AD22 より後に変わったかは確かめていない。`sources/wiki-jp-crawl/text/` にある、拡張の 2021 年版の文面の変更をまとめたページが Adventures の札で挙げるのは、Coin of the Realm と Royal Carriage の呼ぶ時の言い方、Coin of the Realm、Relic、Treasure Trove の書き出し、Bridge Troll の言い直し（2022 年の版がさらに改めた）で、どれも挙動を変えない。

そのほかの出典の記号は [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号)にある。ほかに、DA p.4 は `sources/rulebooks/text/Dominion-Rules-DarkAges.txt`（2020 年の版）の印刷された p.4 である。モデルと性質は [play-in-place.md](../../design/play-in-place.md)。エンジンは、酒場マットの札を呼ぶこと（`turn::fire`）、Ratcatcher、Royal Carriage とその使い直し（`Step::Replay`）を動かす（下の節）。Inheritance の購入（`BuyAnswer::Event`）と Estate の使用も動かす（Inheritance の節）。-1 Card と -1 コインのトークンを置く Relic と Event の Ball も動かす。

## Reserve の札（共通の決まり）

`sources/wiki-jp/` に Ratcatcher のページも Reserve の札だけのページもなかった（2026-12-17 に一覧を読んだ）。この節と Ratcatcher の節は、2015 年の AD、2020 年の DA、Dominion2nd、Dominion-Alchemy-Rules、Royal Carriage のページ（RC詳細、RCコメント）、Possession のページ（PO詳細）、5つのエラッタのページ（2019 年、2022 年、2023 年の追加ターン、2024 年、2025 年 2 月）に拠る。どのエラッタのページにも、Ratcatcher と、Reserve の札を呼ぶことの決まりを変える項はない。関わるのは、2019 年のページで消息不明ルールが移動阻止ルールに改名されたこと（E19移動。下の 8）だけである。2022 年のページの Wine Merchant の酒場マットの効果は、Buy フェイズの終わりに誘発する効果の変更で、呼ぶことの決まりではない。

1. 使うと、指示の一部として、その札を持ち主の酒場マットに置く。プレイヤーはそれぞれ自分の酒場マットを持つ（AD p.5）。
2. 酒場マットの札は場にない。何もせずに何ターンでも残り、Clean-up で捨てない（AD p.5、p.7、RC詳細）。
3. 酒場マットの札は両方のプレイヤーが見る。AD p.5 は表か裏かを書かず、ユーザーの回答による（Q-0025）。エンジンは公開として扱う（[engine-architecture.md](../../design/engine-architecture.md) の「見えるもの」の表）。
4. 呼ぶこと: 札ごとに決まった時に、持ち主は札をマットから場に出してよい（任意）。呼ぶと、区切り線の下の指示に従う。使った時の指示（線の上）は繰り返さない（AD p.5）。呼ぶことは Action を使うことではなく、そのターンに使える Action を減らさない（AD p.5）。使ったことに働く効果は起きない（読み: AD p.5 が呼ぶことと使うことを分ける）。
5. 呼んだ札は場にあり、そのターンの Clean-up で、場のほかの札と一緒に捨てる（AD p.5、p.7、RC詳細）。
6. 同じ時に何枚でも呼べ、同じ種類の2枚もそれぞれ呼べる（AD p.5 の例は、ターンの始めに2枚の Ratcatcher を呼んでから Action を使う）。マットに残る間だけ呼べる。
7. ゲームの終わりに、マットの札は持ち主の札として数える（AD p.5、RC詳細）。Gardens のように持つ札を数える札も数える（読み: AD p.5 はデッキに含めると書く）。
8. 自分を動かす指示（自分を酒場マットに置く）は、使った時からその札が場を離れていれば何もしない。場を離れて戻った札も動かない（DA p.4、E19移動）。そのため、Throne Room で Reserve の札を使うと、1回目に札がマットへ移り、2回目は移動のほかの指示（Ratcatcher なら +1 Card と +1 Action）だけを行う。場にある同じ種類の別の札（呼んだ札など）を代わりに動かすこともない（DA p.4 の、効果が期待する場所にない札を動かせないという決まりからの読み。RCコメント の 2024-11 の書き込みも、使ってマットに移った Royal Carriage と、呼んで場にある Royal Carriage を、移動阻止ルールの上で別の札として扱う）。何もその Throne Room を場に残さないので、そのターンの Clean-up で捨てる（Throne Room が残るのは、使った Duration が残る時である。Seaside2nd p.3）。
9. Possession のターン: 呼べるのは操られた人の酒場マットの札で、呼ぶか、呼んだ札が尋ねることは操る人が決める。呼んだ札は操られた人の札で、Clean-up で操られた人の捨て札に行く。廃棄させる札は Possession の決まりで脇に置き、Clean-up の後に操られた人の捨て札に戻る（Dominion-Alchemy-Rules p.5）。操る人の酒場マットの札は、そのターンに呼べない。例外は Duplicate で、獲得した人が呼ぶので、操る人に回った獲得には操る人の Duplicate を呼べる（Q-0101）。例外のほかはユーザーの回答（Q-0024。確かではないが正しいはず、という答え）による。出典はこの答えを支える（操られたターンは操られた人のターンで、操る人がその人の決定を全部行い、カードの「あなた」は操られた人を指す。Dominion-Alchemy-Rules p.5、PO詳細）が、Reserve の札を呼ぶことを名指ししない。Q-0024。

呼ぶ時とそれ以外の出方（AD p.5、p.11–16、p.20）。

| 時 | 札 | 条件 |
|---|---|---|
| 持ち主のターンの始め | Ratcatcher、Guide、Transmogrify、Teacher | なし |
| Action の使用を解決し終えた直後 | Royal Carriage、Coin of the Realm | Royal Carriage だけは、その札がまだ場にある |
| 札を獲得した時（どのターンでも） | Duplicate | コスト 6 以下 |
| 自分の Buy フェイズの終わり | Wine Merchant（呼ばずに捨て札へ） | 残りコインが 2 以上 |
| 呼ばない | Distant Lands、酒場マットの Copper（Miser） | 終了時の点と Miser の数だけに使う |

どれも任意である。山札が尽きてもマットの札はシャッフルに入らない。

エンジンでの形。

- 使うと `Plan::to_tavern(me)`（`Step::MoveThis`）が、`me` の「この札」（`This::InPlay` の場の記録 `PlayRef`）だけを動かす。記録は札が場を離れると世代が変わるので、古い記録の移動は何もしない（`Zones::apply` の `Move::LeavePlay`）。種類の数では動かさないので、同じ種類の別の札は動かない。「この札」が場の札でない時（`This::Supply`、`This::Aside`）も何もしない。この決まりは、置いたまま使う札の単位（Band of Misfits）がそのまま使う（[play-in-place.md](../../design/play-in-place.md) の「今の宣言では表せない規則」の 4）。
- 窓が酒場マットの札を選ぶと、`turn::fire` が札を呼ぶ。マットから場へ、自分の場の記録を持たせて出し（`Zones::enter_play`）、その `Me` を `Fired::me` に入れてトリガーを動かす。使用の数、`Played` の窓、Action の数は動かさない。呼んだ札の記録は使用中でないので、ほかの場の札と同じく数に落とせる。
- 窓は酒場マットの源に使用済みの印を付けない。印を付けるかは、窓が出したトリガーの区画で決め、手札に同じ種類があるかを読まない。手札を読むと、相手に見える窓の印が、手札に同じ種類があることを示してしまう（テスト `calling_with_a_copy_in_hand_or_none_looks_the_same_to_the_other_player`）。
- 酒場マットは観測で両方に見える（`Zone::Tavern`）。

## Traveller と交換（共通の決まり）

- 系統は2つある。Page、Treasure Hunter、Warrior、Hero、Champion の順と、Peasant、Soldier、Fugitive、Disciple、Teacher の順である（AD p.6）。Champion と Teacher は Traveller でなく、交換の先がない。
- Page と Peasant は Supply の王国の山（各 10 枚）である。残りの 8 種は Supply の外の山（各 5 枚、AD p.3）で、買うことも獲得することもできず、交換でだけ手に入る。この山が空でも、ゲームの終わりの空の山に数えない（AD p.6）。
- 交換する時は、Traveller を場から捨てる時である。任意で、その札を元の山に戻し、次の札を山から取って持ち主の捨て札に置く（AD p.5–6）。手札などから捨てる時は交換できない。
- 次の札の山が空なら交換できない。場から捨てる時に働くものが複数あれば、持ち主が順を選ぶ。そのため、先に Soldier を Fugitive にすれば、山に戻った Soldier を Peasant が取れる（AD p.6）。
- 交換は獲得でも廃棄でもない。獲得や廃棄で働くもの（Travelling Fair、Duplicate、Tomb など）は起きない（AD p.6、p.19）。
- Possession のターン: 交換は獲得でも廃棄でもないので、Possession の効果は働かない（PO詳細）。交換した札は操られた人のもので、その人の捨て札に行く。交換するかは操る人が決める。
- Command や Way が Supply の Page や Peasant を場に出さずに使っても、場から捨てないので交換は起きない（BM場外）。
- 交換は公開の動きで、両方が分かる（読み: どちらの山も見えるところにある）。

## 山に置くトークン

- 各プレイヤーは +1 Card、+1 Action、+1 Buy、+1 コイン、-2 コスト、廃棄、Estate のトークンを1つずつ持つ（AD p.6–7）。置き直すと前の場所から離れる。全部公開である。
- Estate のトークンのほかは、Action の Supply の山に置く。空の山にも置けて、空の山でも働く（AD p.6）。1つの山に何種類、何人分あってもよく、全部働く。
- +1 のトークン4種: 持ち主がその山の札を使うたびに、札の指示の前にボーナスを得る（AD p.6）。使い直せば使い直すたびに得る。Duration の後のターンの効果では得ない。Way を使った使用でも得る（ME p.3）。Band of Misfits や Overlord が Supply の札を使う時は、使う側の山と使われる側の山の両方のトークンが働く（BM例2）。Estate が脇の札を使う時も、脇の札の山のトークンが働く（Q-0022）。Estate の山は Action の山でないので置けない（IN詳細）。
- -2 コストのトークン（Ferry）: 持ち主のターンの間、その山の札のコストが 2 下がる。0 未満にならない（AD p.7、p.16）。
- 廃棄のトークン（Plan）: 持ち主がその山の札を獲得した時、手札1枚を廃棄してよい（E22）。
- 混ざった山（Knights など）のトークンは、山のどの札にも働く（AD p.19 の Seaway の例）。
- Possession のターン: 働くのは操られた人のトークンだけで、そのターンに置くよう指示されたトークンは操られた人のもののままである（POトークン）。廃棄のトークンは、操られた人が何も獲得せず、操る人のトークンは働かないので、どちらも働かない（Q-0104）。

## 旅トークン

- 各プレイヤーが1つ持ち、表で始まる。公開である（AD p.6、p.12）。
- Ranger、Giant、Pilgrimage は、まず裏返し、次に向きを見て効果を決める。向きは3種で共有し、何が裏返したかは関係しない（AD p.14、p.18）。最初の裏返しでは裏になる。
- Possession のターン: 裏返すのは操られた人の旅トークンである（PO詳細）。

## -1 Card と -1 コインのトークン

各プレイヤーが1つずつ持ち、公開である。すでに受けている人がもう一度受けても何も変わらない（AD p.7）。Possession のターンに操られた人が受けるか持っているトークンは、操られた人のもので、その人の引きとコインに働く（PO詳細）。

-1 Card のトークン（Relic、Borrow、Raid）。

- 持ち主の山札の上に置く。空の山札にも置ける（AD p.7）。
- 次に札を引く指示（+Cards、引く）で1枚少なく引き、トークンを外す。Clean-up の次の手札も対象で、5 枚が 4 枚になる（AD p.7）。
- 手札が何枚かになるまで引く指示（基本セットの Library など）では、引きを1回飛ばしてトークンを外し、そのまま引き続ける。指示の枚数には届くので、トークンは何も減らさない（AD22 p.5）。
- 公開する、見る指示には働かず、外れない。終わったら山札の上に戻す（AD p.7）。Raze と Scouting Party がそうである（AD p.14、p.18）。
- トークンの面は、札を引くはずの時に、引く代わりにトークンを失うと書く（AD p.4 の画像）。そのため、引ける札が1枚もなくても外れると読む（Q-0100）。

-1 コインのトークン（Ball、Bridge Troll）。

- 持ち主の前に置く。次にコインを得る時、出どころによらず 1 少なく得て、トークンを外す（AD p.7）。
- 0 コインを得ても外れない（AD p.7 の Miser の例）。1 コインを得る時は、何も得ずに外れる。

## Event（共通の決まり）

- Buy フェイズに、カードを買える時に、代わりに Event を買える。コストを払い、Buy を1つ使い、効果を行う。Event は手に入らない（AD p.5）。
- Event を買うことはカードの購入でも獲得でもない。Haunted Woods や Swamp Hag は働かない（AD p.5、p.12、p.15）。Event の効果で得る札は通常の獲得で、獲得で働くものが起きる。
- Event を買った後は、そのターンに財宝を出せない（AD p.5）。
- 同じ Event は、Buy とコインがあれば何回でも買える。ただし「ターンに1回」の Alms、Borrow、Pilgrimage、Save と、「ゲームに1回」の Inheritance は除く（AD p.5、p.16–18）。
- Event のコストは、Bridge Troll のようなコストを下げる効果で変わらない（AD p.5）。
- Possession のターン: 買うのは操る人が決め、「あなた」は操られた人を指す（PO詳細）。獲得は操る人に回る（[alchemy.md](alchemy.md)）。
- 王国を決める時の Event は対局に 2 枚までが推奨である（AD p.4）。エンジンの決まりではない。

## Duration（共通の決まり）

- することが残る札は Clean-up で捨てず、最後に何かをするターンの Clean-up まで場に残る（AD p.5）。することがなくなれば、そのターンに捨てる。
- 次のターンは、種類を問わず持ち主の次のターンである。同じ時の効果と、酒場マットの札を呼ぶことは、持ち主が順を選ぶ（AD p.8）。
- Throne Room、Disciple、Royal Carriage が Duration を直接使い直すと、その札と一緒に場に残る（AD p.5、p.15、p.20）。別の使い直す札を通しただけの札は残らない（[seaside.md](seaside.md) の共通の決まり）。
- ターンの終わりに場にない Duration の、後に残る効果は失う（E25持続）。
- Band of Misfits、Overlord、Estate、Way of the Mouse は Duration を選べない（E25表）。
- この拡張の Duration は Amulet、Bridge Troll、Caravan Guard、Champion、Dungeon、Gear、Haunted Woods、Hireling、Swamp Hag である。

## ほかの札との関係

札の項に書かない限り、次のとおりである。

- Throne Room（と Disciple、呼んだ Royal Carriage）: 指示を2回行う。自分を動かす指示は、札がもう場になければ何もしない（上の Reserve の 8 と同じ）。
- Band of Misfits、Overlord、Estate、Way of the Mouse: 選んだ札は場に出ない。自分を動かす指示（酒場マットへ置く、自分を廃棄する）は失敗し、場から捨てる時の指示は起きない（BM置く、BM場外）。そのため、これらで使った Reserve は酒場マットに置かれず、後で呼べない。Supply の外の札は選べない。
- Moat（と Champion）: Attack の影響を受けるかは、使った時に決まる。後で働く部分（Haunted Woods、Swamp Hag）も、その時に見せなければ防げない（AD p.13、p.15）。
- Outpost などの追加ターン: 次のターンが自分の追加ターンなら、「次の自分のターンまで」の効果は相手に働かないまま終わる（AD p.12–13、p.15）。
- Possession: 操られたターンは操られた人のターンで、札の「あなた」は操られた人を指し、決定は操る人が行う（PO詳細）。操られた人が得るはずの札は操る人が、指された場所ではなくふだんの獲得先に得る（[alchemy.md](alchemy.md) の 7、PO詳細）。購入で働く効果は操られた人に、獲得で働く効果は操る人に働く（同 9、PO詳細）。操られた人は何も獲得していないので、獲得した札を読む効果は何も得ない（同 8、PO詳細）。トークンと酒場マットは操られた人のものを使う（POトークン、Q-0024）。例外は、操る人の獲得に応じる Duplicate である（Q-0101）。
- 見え方: 使う、獲得する、廃棄する、公開する、捨て札の一番上、場、酒場マット、トークンは両方が見る。引いた札、手札、裏向きに脇に置いた札は持ち主（と操る人）だけが見る。何枚かを同時に捨てる時、相手に分かるのは枚数と一番上の1枚である（Dominion2nd p.7、p.9）。

## 王国カード: コスト 2 と 3

Ratcatcher（コスト 2）は次の節にある。Page と Peasant（コスト 2）は Traveller の節にある。

- **Raze**（コスト 2、Action、AD p.14）: +1 Action。この札か手札の1枚を廃棄する（どれか1枚は必須）。廃棄した札のコインのコストと同じ枚数を山札の上から見て、1枚を手札に加え、残りを捨てる。
  - コスト 0 なら何も見ない。札が足りなければある分を見る。1枚でも見れば、手札に加える1枚は必須である。
  - コストは廃棄した時の値で、Potion と Debt の部分は数えない（読み。[Q-0461](../open-questions.md)）。見る札は持ち主だけが知り、廃棄した札と捨てて一番上になる札は両方が見る。
  - 見るので、-1 Card のトークンは働かず外れない。
  - 手札が空なら、廃棄できるのはこの札だけである。この札を選んで動かせない時（Command 経由など）は、何も見ない（読み: 移動阻止の決まり）。自分を廃棄した Raze には Royal Carriage を呼べない。Throne Room の2回目は、手札の札を廃棄できる。
- **Coin of the Realm**（コスト 2、Treasure・Reserve、AD p.11）: 財宝として使うと +1 コインを得て、自分を酒場マットに置く。
  - Action の札の使用を解決し終えた直後に呼んでよい。呼ぶと +2 Actions。その札が場に残っていなくてもよい（AD p.11、RC詳細の余談）。呼んでも、もうコインは出ない。
  - 何枚でも呼べる。Royal Carriage と同じ時に並び、順は持ち主が選ぶ（AD p.8）。呼んだ札はそのターンの Clean-up で捨てる。
  - 財宝なので Throne Room は使えない。Storyteller で Action フェイズに使える。使うと山札の巡りから外れるので、まとめて出す財宝に入れない（読み）。
- **Amulet**（コスト 3、Action・Duration、AD p.10）: 今と次のターンの始めに、それぞれ1つを選ぶ。+1 コイン、手札1枚の廃棄、Silver の獲得（捨て札へ）である。
  - 2回の選択は同じでも違ってもよい。手札がなくても廃棄を、Silver の山が空でも獲得を選べて、その時は何もしない（読み）。
  - 次のターンの選択は必ずあるので、必ず次のターンまで場に残る。Throne Room なら今2回、次のターンに2回選ぶ。
- **Caravan Guard**（コスト 3、Action・Duration・Reaction、AD p.11）: +1 Card、+1 Action。次のターンの始めに +1 コイン。
  - 他のプレイヤーが Attack を使った時、その解決の前に、手札のこの札を使ってよい。札は場に出て、指示を行う。防ぐ効果はない。
  - 何枚でも順に使え、その引きで手に入れた Caravan Guard や Moat も続けて使える（AD p.8、p.11）。[turn-structure.md](../turn-structure.md) の W4 は Reaction を1つの窓で種類ごとに1回しか選ばせないので、Caravan Guard は [seaside.md](seaside.md) の Pirate と同じく W4 から外す。
  - 相手のターンに得る +1 Action、+1 Buy は使い道がなく、持ち越さない。+1 コインは、相手から受けた -1 コインのトークンを外すのに使われる（AD p.11）。
  - 使用なので、山のトークンと Champion の +1 Action が働く。相手のターンの Clean-up では場に残り、持ち主の次のターンの Clean-up で捨てる。
  - Relic に使うと、先に Caravan Guard の引きを行い、その後でトークンを受ける（AD p.14）。
  - 使った札は両方が見る。引いた札は持ち主だけが見る。反応の窓があることが相手に分かるのは、エンジンの今の仮定である（Q-0012 のまだ聞いていない項目）。
- **Dungeon**（コスト 3、Action・Duration、AD p.11）: +1 Action。2枚引き、その後手札2枚を捨てる（必須。引いた札でなくてもよい）。次のターンの始めにも、2枚引いて2枚捨てる。手札が 2 枚未満ならある分を捨てる（Dominion2nd p.4）。
- **Gear**（コスト 3、Action・Duration、AD p.12）: 2枚引く。その後、手札から 2 枚まで（0 枚でもよい）を裏向きに脇に置く。次のターンの始めに手札に加える。
  - 0 枚なら、することがなく、そのターンに捨てる。脇の札は持ち主が見られ、相手には枚数が分かる。
  - Throne Room では使用ごとに引いて脇に置き、次のターンに全部戻る。
- **Guide**（コスト 3、Action・Reserve、AD p.12）: +1 Card、+1 Action、自分を酒場マットに置く。持ち主のターンの始めに呼んでよい。呼ぶと、手札を全部捨てて 5 枚引く。
  - 手札が空でも呼べる（AD p.15、Dominion2nd p.4、Q-0023）。引きには -1 Card のトークンが働く。
  - Gear の脇の札を戻す、Amulet の選択などとの順は持ち主が選ぶので、捨てる札が変わる（AD p.8）。

## Ratcatcher

- コストは 2 コイン、種別は Action と Reserve（`data/cards/adventures/ratcatcher.toml`）。
- 使うと +1 Card、+1 Action、自分を酒場マットに置く（AD p.14）。引いた札は持ち主だけが見る（Dominion2nd p.8）。
- 呼ぶ時: 持ち主のターンの始め。任意である（AD p.5、p.14）。ターンの始めに起きるほかのこと（Caravan の次のターンの引きなど）とは、プレイヤーが選んだ順に行う（AD p.8、p.14）。どのターンでも始めは同じで、Outpost のターンと Possession のターン（上の 9）も含む。
- 呼ぶと、マットから場に出て、手札の札を1枚廃棄する。廃棄は必須で、手札のどの札でもよい（AD p.14）。廃棄した札は両方が見る（廃棄置き場は表向きで、誰でも見てよい。Dominion2nd p.8）。
- 手札が空でも呼べ、何も廃棄しない（Q-0023、出典から答えた）。Ratcatcher の注は手札が空の場合を書かない。AD p.15 の Transmogrify（呼ぶと手札を1枚廃棄する別の Reserve の札）の注は、廃棄する札がない時の続きを書いており、手札が空でも呼べることを前提にしている。Dominion2nd p.4 は、書いたことを全部はできない札も使え、できることだけを行うとする。
- 呼んだ Ratcatcher は、そのターンの Clean-up で場のほかの札と一緒に捨てる（AD p.14）。
- Throne Room で使うと、+1 Card と +1 Action を2回ずつ得て、マットへの移動は1回だけ起きる。Throne Room はそのターンの Clean-up で捨てる（上の 8）。
- テスト（`engine/src/cards/adventures/ratcatcher.rs`）: `ratcatcher_draws_a_card_gives_an_action_and_goes_to_its_owner_s_mat`、`ratcatcher_is_called_at_its_owner_s_next_turn_and_trashes_a_card_from_hand`、`two_ratcatchers_on_the_mat_are_called_one_at_a_time_in_one_window`、`a_ratcatcher_called_with_an_empty_hand_moves_into_play_and_trashes_nothing`、`with_caravan_s_draw_waiting_the_player_orders_the_call_and_the_draw`、`throne_room_moves_its_ratcatcher_to_the_mat_once_and_never_the_called_copy`、`in_a_possessed_turn_the_possessor_calls_from_the_possessed_player_s_mat`、`the_possessor_s_own_mat_offers_nothing_in_the_possessed_turn`、`a_ratcatcher_played_before_an_outpost_turn_is_called_at_its_start`、`a_ratcatcher_on_the_mat_counts_among_its_owner_s_cards_at_the_end`、`a_ratcatcher_on_the_mat_is_counted_once_at_the_end`、見え方の5つ（引いた札、手札に同じ種類があるかないか、廃棄した札、持ち主から見た使用と呼び出し、Possession のターンの両方のプレイヤー）。

## 王国カード: コスト 4

Royal Carriage（コスト 5）は下の節にある。

- **Duplicate**（コスト 4、Action・Reserve、AD p.11–12）: 使うと自分を酒場マットに置く。コスト 6 以下の札を獲得した時に呼んでよい。呼ぶと、同じ札をもう1枚、Supply から捨て札に獲得する。
  - 相手のターンの獲得でも呼べる。呼んだ札は、そのターンの Clean-up で捨てる。
  - コストは獲得した時の値である。Potion や Debt を含むコストは対象外と読む。
  - 何枚でも呼べる。複製で得た札にも、残りの Duplicate を呼べる。
  - Supply の外の札は複製できない。山が空なら呼んでも何も得ない（読み。呼ぶことは任意である）。
  - Possession のターンに札が操る人へ回る時、呼べるのは操る人の Duplicate だけである。操られた人は何も獲得していない（Q-0101）。
- **Magpie**（コスト 4、Action、AD p.13）: +1 Card、+1 Action。山札の一番上を公開する。財宝なら手札に加える。Action か勝利点カードなら Magpie を1枚獲得する。両方の種別を持つ札は両方を行う。ほかは山札の上に残る。
  - Magpie の山が空なら獲得しない。公開する札がなければ何もしない。
- **Messenger**（コスト 4、Action、AD p.13、E22）: +1 Buy、+2 コイン。山札の全部を捨て札置き場に置いてよい（捨てることではない）。
  - この札の獲得が、自分の Buy フェイズで最初の獲得の時、コスト 4 以下の札を1枚獲得し、他のプレイヤーも同じ札を1枚ずつ獲得する（必須）。AD の「そのターン最初の購入」は旧い規則である。
  - 買う以外の獲得（Alms などの Event）でもよい。Action フェイズの獲得では起きない。
  - 配る山が尽きたら、残りのプレイヤーは何も得ない。選べる札がなければ何も起きない。
  - 山札を捨て札置き場に置く時、中身は持ち主も見ず、両方に分かるのは枚数と、置いた後の一番上の札である（読み: Dominion2nd p.9 は捨て札を調べることを許さず、一番上を公開とする。どの札が一番上になるかを書いた出典はない）。
  - Possession のターンは、獲得するのが操る人で、手番の人の Buy フェイズの獲得でないので起きないと読む。
- **Miser**（コスト 4、Action、AD p.13）: 1つを選ぶ。手札の Copper 1枚を酒場マットに置く。または、酒場マットの Copper 1枚につき +1 コイン。
  - どちらも、何も起きなくても選べる。マットの Copper は場になく、終了時に数える。両方に見える。呼ぶ札ではない。
- **Port**（コスト 4、Action、AD p.14、E22）: +1 Card、+2 Actions。山は 12 枚。
  - この札を獲得した時（買う以外でも）、Port をもう1枚獲得する。そのもう1枚ではこの効果は起きない。山が空なら何もない。
  - Possession のターンは獲得で働くので、もう1枚も操る人が得る（alchemy.md の 9）。
  - Duplicate で得た Port では起きると読む（この効果で得た札ではない）。AD の「買った時だけ」は旧い規則である。
- **Ranger**（コスト 4、Action、AD p.14）: +1 Buy。旅トークンを裏返し、表なら +5 Cards。
- **Transmogrify**（コスト 4、Action・Reserve、AD p.15）: +1 Action、自分を酒場マットに置く。持ち主のターンの始めに呼んでよい。呼ぶと手札1枚を廃棄し、その札よりコストが 1 多いまでの札を1枚、Supply から手札に獲得する。
  - 廃棄も獲得も必須である。同じ名前や安い札も選べる。手札がなければ何もしない（呼ぶことはできる、Q-0023）。獲得できる札がなければ廃棄だけになる。
  - Possession のターンは、廃棄した札を脇に置き、獲得する札は手札ではなく操る人の捨て札に行く（alchemy.md の 7）。
  - Potion と Debt を含むコストの比べ方は Q-0008。

## 王国カード: コスト 5 と 6

- **Artificer**（コスト 5、Action、AD p.10）: +1 Card、+1 Action、+1 コイン。手札を何枚でも捨てる（0 枚でもよい）。その後、捨てた枚数とちょうど同じコインのコストの札を、Supply から山札の上に獲得してよい。
  - 0 枚ならコスト 0 の札を獲得できる。捨てた後に獲得しないこともできる。Potion や Debt を含むコストは「ちょうど」にならない。
  - Possession のターンは、獲得する札が山札の上ではなく操る人の捨て札に行く（alchemy.md の 7）。
- **Bridge Troll**（コスト 5、Action・Attack・Duration、AD p.10–11、E22）: 他のプレイヤーは -1 コインのトークンを受ける。このターンと持ち主の次のターンの間、札のコストが 1 下がる（0 未満にならない）。今と次のターンの始めに +1 Buy。
  - コストの減少は全部の札（手札、山札、Supply）にかかり、使用ごとに重なる。Event は下がらない。
  - AD の「場にある間」は旧い規則である。効果は場ではなく使用が登録する。ただし、ターンの終わりに場になければ後の効果は失う（E25持続）。
  - Moat や Champion は、トークンを防ぐ。コストの減少は持ち主のターンの効果で、防げない（読み）。
- **Distant Lands**（コスト 5、Action・Reserve・Victory、AD p.11）: 使うと自分を酒場マットに置く。呼べない。終了時に酒場マットにあれば 4 勝利点、ほかの場所なら 0 点。2人戦の山は 8 枚。
  - どこにあっても持ち主の札に数える。Command が使っても置かれず、0 点のままである。
- **Giant**（コスト 5、Action・Attack、AD p.12）: 旅トークンを裏返す。裏なら +1 コインだけ。表なら +5 コインを得て、他のプレイヤーは山札の一番上を公開し、コストが 3 以上 6 以下なら廃棄し、そうでなければ捨てて Curse を1枚獲得する。
  - 裏の回でも Attack の使用なので、Moat や Caravan Guard を使える。
  - 範囲は Potion を含むコストを含まない。`*` の付くコストは含む。Curse の山が空なら獲得しない。山札も捨て札もない時も Curse を獲得する（AD22 p.7）。
- **Haunted Woods**（コスト 5、Action・Attack・Duration、AD p.12–13、E22）: 持ち主の次のターンの始めまで、他のプレイヤーは、買った札を獲得した時に、手札を全部、好きな順で山札の上に置く。次のターンの始めに +3 Cards。
  - AD の「購入時」は、今は「買った札の獲得時」で、獲得への Reaction と並ぶ。買う以外の獲得と Event では起きない。
  - 手札がなければ何もない。順は手札を置く人だけが知り（読み: 裏向きの山札に置く）、枚数は両方に見える。
  - Possession のターンに操られた人が札を買っても、その人は獲得せず、獲得する操る人は買っていないので、何も起きない（Q-0102）。
  - Attack の効果は次のターンが始まると消え、+3 Cards より後には残らない（E22）。
- **Lost City**（コスト 5、Action、AD p.13）: +2 Cards、+2 Actions。この札を獲得した時、他のプレイヤーは1枚引く（必須。-1 Card のトークンが働く）。Possession のターンは獲得するのが操る人なので、引くのは操られた人である（alchemy.md の 9）。
- **Relic**（コスト 5、Treasure・Attack、AD p.14）: +2 コイン。他のプレイヤーは -1 Card のトークンを受ける。
  - 財宝の使用でも Attack なので、Moat の公開と Caravan Guard を使える。財宝なので Throne Room は使えない。
- **Royal Carriage** は下の節にある。
- **Storyteller**（コスト 5、Action、AD p.15、E22）: +1 Action。手札の財宝を 3 枚まで使う（1枚ずつ、順は自由）。その後 +1 Card。持っているコインを全部払い、払った 1 コインにつき +1 Card。
  - 支払いは必須で、ターンの前の分も含む。Potion と Debt は払わない。AD の「+1 コイン」は旧い規則で、今は +1 Card である。
  - 使った財宝は場に残り、財宝の使用時の効果（Relic、Treasure Trove、Coin of the Realm）も働く。これは購入ではないので、後の Buy フェイズでも財宝を出せる（読み）。
  - -1 コインのトークンがあれば、次に得るコインが 1 減ってから払う。
- **Swamp Hag**（コスト 5、Action・Attack・Duration、AD p.15、E22）: 持ち主の次のターンの始めまで、他のプレイヤーは、買った札を獲得した時に Curse を1枚獲得する。次のターンの始めに +3 コイン。
  - 使った Swamp Hag の数だけ重なる。Curse の山が空なら何もない。買う以外の獲得と Event では起きない。Port がもう1枚獲得する分は買った札でない。
  - Possession のターンに操られた人が札を買っても、Curse は誰も得ない（`possession.txt` のコメント欄、Q-0102）。
- **Treasure Trove**（コスト 5、Treasure、AD p.16）: +2 コイン。Gold と Copper を1枚ずつ捨て札に獲得する（必須）。片方の山が空でも、もう片方は得る。順は Gold、Copper と読む。
- **Wine Merchant**（コスト 5、Action・Reserve、AD p.16、E22）: +1 Buy、+4 コイン、自分を酒場マットに置く。自分の Buy フェイズの終わりに、使わずに残るコインが 2 以上なら、この札をマットから捨て札にしてよい。
  - 何枚あっても、残り 2 コインで全部を捨てられる。場には出ない（場から捨てる時の効果は起きない）。
  - 何も買わないターンにも Buy フェイズの終わりはある。Villa などで Action フェイズに戻る時の終わりにも起きる（E22）。
- **Hireling**（コスト 6、Action・Duration、AD p.13）: この後のゲーム中、持ち主の各ターンの始めに +1 Card。場に残り続ける。Throne Room で使えば2枚で、Throne Room も残り続ける。

## Royal Carriage

- コストは 5 コイン、種別は Action と Reserve（RC表）。
- 使うと +1 Action、自分を酒場マットに置く（RC表、AD p.14）。酒場マットの札は場になく、Clean-up で捨てない。ゲームの終わりにはデッキに数える（RC詳細、AD p.5）。
- 呼ぶ時: Action の札の使用を解決し終えた直後で、その札がまだ場にある時に、呼んでもよい。呼んだら、その札を必ずもう一度使う（RC詳細、AD p.14–15）。呼ぶことは使うことでなく、Action を使わない（AD p.5）。
- 呼んだ Royal Carriage は場に出て、呼んだターンの Clean-up に捨てる（RC詳細、AD p.5）。
- 何回か使われる札（Throne Room で使った札など）は、使用ごとに解決の後で呼べる。別の札を使う札では、使われた札と使った札のそれぞれの解決の後に呼べる（RC詳細）。
- 同じ札に何枚でも呼べる（AD p.15）。
- 呼べない時: 使った後に場にない札（酒場マットに置いた Reserve、自分を廃棄した札、島など）、Command が Supply から使った札や Estate が使った脇の札（場にない）、呼んだ Reserve の札（呼ぶことは使うことでない）、一度場を離れて戻った札（RC詳細、AD p.14、BM場外）。Command の使用そのものの後には呼べる（RC詳細）。
- Buy フェイズの Treasure でもある Action、Night の Action、相手のターンに Reaction で使った Action にも呼べる（RC詳細）。
- 使い直しの扱いは Throne Room の規則による（RC詳細）。そのため、Band of Misfits や Overlord を使い直すと、使うたびに選び直す（RC詳細と BM詳細 からの読み）。Way のある対局では、使い直すたびに Way を使うかを選ぶ（Dominion-Menagerie-Rules p.3 からの読み）。
- Duration を使い直した Royal Carriage は、その Duration が場を離れるまで残る。Duration が場を離れたターン（多くは次のターン）の Clean-up で捨てる（RC詳細、AD p.15）。Duration の後のターンの効果の時には呼べない（RC詳細）。使い直しに Way を使って Duration が場を離れた時は、そのターンの Clean-up で捨てる（RC詳細）。
- Duration でない札を使い直した Royal Carriage は、その札が残る理由を持たないので、呼んだターンの Clean-up で捨てる（RC詳細、RCコメント の 2026-05 の答え。E19持続）。
- Possession のターン: 呼ぶのは操られた人の酒場マットの Royal Carriage で、呼ぶかは操る人が決める（PO詳細 と RC詳細 からの読み。直接書いた出典はない。上の Reserve の札の 9、Q-0024）。

## Traveller の2系統

交換の決まりは上の「Traveller と交換」にある。`*` は Supply の外の札である。

- **Page**（コスト 2、Action・Traveller、AD p.13）: +1 Card、+1 Action。場から捨てる時、Treasure Hunter に交換してよい。
- **Treasure Hunter**（コスト 3*、Action・Traveller、AD p.21）: +1 Action、+1 コイン。右隣のプレイヤー（2人戦では相手）がその人の直前のターンに獲得した枚数だけ、Silver を獲得する。Warrior に交換してよい。
  - 買う以外の獲得も数える。交換は数えない。相手がまだターンをしていなければ 0 枚。Silver が足りなければある分を得る。
  - 相手の直前のターンが操られたターンなら、獲得したのは操る人なので 0 枚と読む。
- **Warrior**（コスト 4*、Action・Attack・Traveller、AD p.21）: +2 Cards。自分の場の Traveller（この札を含む）1枚につき1回、他のプレイヤーは山札の一番上を捨て、コストがちょうど 3 か 4 なら廃棄する。Hero に交換してよい。
  - Potion を含むコストは当たらない。`*` の付くコストは当たる。捨てる札がなければ何もしない。廃棄した札と捨てた札は両方が見る。
- **Hero**（コスト 5*、Action・Traveller、AD p.20）: +2 コイン。財宝を1枚獲得する（必須。そのゲームの Supply のどの財宝でもよい。捨て札へ）。Champion に交換してよい。
- **Champion**（コスト 6*、Action・Duration、AD p.19）: +1 Action。この後のゲーム中、他のプレイヤーの Attack は持ち主に影響せず、持ち主が Action を使うたびに、札の指示の前に +1 Action を得る（E22）。場に残り続ける。
  - 防ぐのは選べない。これより前に使われた Attack には働かない（AD p.19）。2枚あれば +2 Actions。
- **Peasant**（コスト 2、Action・Traveller、AD p.13）: +1 Buy、+1 コイン。Soldier に交換してよい。
- **Soldier**（コスト 3*、Action・Attack・Traveller、AD p.20）: +2 コイン、自分の場のほかの Attack の札 1 枚につき +1 コイン。手札が 4 枚以上の他のプレイヤーは、1枚選んで捨てる。Fugitive に交換してよい。
  - 数えるのは場にある札で、このターンに使った回数ではない。前のターンから残る Duration の Attack も数える。
- **Fugitive**（コスト 4*、Action・Traveller、AD p.20）: +2 Cards、+1 Action。その後、手札1枚を捨てる（必須）。Disciple に交換してよい。
- **Disciple**（コスト 5*、Action・Traveller、AD p.20）: 手札の Action 1枚を2回使ってよい。使ったら、同じ札を Supply から1枚獲得する（必須。山が空や Supply の外の札なら得ない）。Teacher に交換してよい。
  - Action の数は Disciple の 1 だけを使う。2回の使用の間に他の札は使えない。Duration を使えば一緒に残り、交換はそれを捨てる時になる。
- **Teacher**（コスト 6*、Action・Reserve、AD p.20–21）: 使うと自分を酒場マットに置く。持ち主のターンの始めに呼んでよい。呼ぶと、+1 Card、+1 Action、+1 Buy、+1 コインのトークンの1つを、自分のトークンが1つもない Action の Supply の山に置く。
  - 自分の -2 コストと廃棄のトークンがある山にも置けない。相手のトークンや、Estate のトークンで脇に置いた札の山は置ける。
  - すでに置いたトークンは移せる。置ける山がなければ何もしない（読み）。呼んだ Teacher は Clean-up で捨て札になり、引き直して使える。

## Event

コストは `data/cards/adventures/`。共通の決まりは上の「Event（共通の決まり）」にある。

- **Alms**（コスト 0、AD p.16）: ターンに1回。場に財宝がなければ、コスト 4 以下の札を1枚獲得する（捨て札へ。必須）。場に財宝があれば何もないが、Buy は使う。
- **Borrow**（コスト 0、AD p.16）: ターンに1回。+1 Buy。-1 Card のトークンが山札になければ、置いて +1 コイン。すでにあれば +1 Buy だけである。
  - カードの面は +1 Buy を「ターンに1回」の限定の外に書くが（AD p.3 の画像）、注は買うこと自体をターンに1回とする（AD p.16）。注に従う。Save も同じである（AD p.18）。
- **Quest**（コスト 0、AD p.18）: Attack 1枚、Curse 2枚、好きな 6 枚のどれかを捨ててよい。そうしたら Gold を獲得する。
  - 足りなくても Curse や 6 枚を選べる。その時はある分を捨て、Gold は得ない。
  - 見え方（読み。出典は書かない。[Q-0460](../open-questions.md)）: Gold を得る時は、条件にした Attack 1枚か Curse 2枚を、相手が確かめられるように見せる。6 枚の時は枚数で確かめられる。ほかは、何枚かを同時に捨てる時と同じである。
- **Save**（コスト 1、AD p.18）: ターンに1回。+1 Buy。手札1枚を裏向きに脇に置き、ターンの終わりの、次の手札を引いた後に手札に加える。手札がなければ +1 Buy だけである。
- **Scouting Party**（コスト 2、AD p.18）: +1 Buy。山札の上 5 枚を見て 3 枚を捨て、残りを好きな順で山札の上に戻す。5 枚に満たなくても 3 枚捨てる（3 枚以下なら全部捨てる）。-1 Card のトークンは働かない。
  - 見る札と戻す順は、買った人（Possession のターンは操る人も）だけが知る。相手に分かるのは、捨てた枚数と捨て札の一番上である（Dominion2nd p.7、p.9）。
- **Travelling Fair**（コスト 2、AD p.19）: +2 Buys。このターンの残りで札を獲得するたびに、山札の上に置いてよい（獲得ごとに任意）。交換には働かない。
  - Possession のターンは、買った操られた人が何も獲得しないので、何も山札の上に置かれない。操る人の獲得にも働かない（alchemy.md の 8、PO詳細からの読み）。
- **Bonfire**（コスト 3、AD p.16、E22）: 自分の場の Copper を 2 枚まで廃棄する（0 枚でもよい）。それで得たコインは残る。AD の、どの場の札でも廃棄できる規則は旧い。
- **Expedition**（コスト 3、AD p.16）: このターンの Clean-up で引く枚数が 2 増える。重なる。Outpost の 3 枚にも足す。
- **Ferry**（コスト 3、AD p.16）: -2 コストのトークンを Action の Supply の山に置く（必須。前に置いた山からは離れる）。
- **Plan**（コスト 3、AD p.18、E22）: 廃棄のトークンを Action の Supply の山に置く。その山の札を獲得した時（相手のターンでも）、手札1枚を廃棄してよい。AD の「買った時」は旧い規則である。Possession のターンは、操られた人の獲得がなく、操る人のトークンは働かないので、廃棄は起きない（Q-0104）。
- **Mission**（コスト 4、AD p.17、E23）: このターンの後に追加ターンを得る。そのターンはカードを買えず、Event は買える。3 回続くターンは得られない。
  - AD の「ターンに1回」と「直前が自分のターンでなければ」は旧い規則である。追加ターン中でも獲得、使用、交換はできる。順と制限は [turn-structure.md](../turn-structure.md) の追加ターンと、次の点による。
  - 同じターンに Outpost の追加ターンも得た時は、持ち主がどちらを先に行うかを選ぶ（PO詳細の追加ターンの節）。続けて両方を行うと3回続くターンになるので、行うのは一方だけで、追加ターンに札を買えるかはこの選択で決まる。手札はどちらを選んでも Outpost の 3 枚である。エンジンは今、予約した順に取るので、この選択は Mission の実装で足す。
  - 直前のターンが自分の追加ターンか、自分が操られたターンなら、買っても追加ターンは行わない（3回続くため。PO詳細）。
  - Possession のターンに買うと、追加ターンは操られた人のもので、そのターンは操られた人が自分で決める（PO詳細）。
- **Pilgrimage**（コスト 4、AD p.18）: ターンに1回。旅トークンを裏返し、表なら、自分の場の名前の異なる札を 3 枚まで選び、同じ札を1枚ずつ Supply から獲得する（0 枚でもよい）。
  - Supply の外の札や山が空の札を選んでも、その分は得ない。酒場マットの札は場にないので選べない。獲得の順は持ち主が選ぶ（読み: 出典は順を書かない）。
- **Ball**（コスト 5、AD p.16）: -1 コインのトークンを受ける。コスト 4 以下の札を2枚、1枚ずつ獲得する（同じ札でもよい）。
- **Raid**（コスト 5、AD p.18）: 自分の場の Silver の数だけ Silver を獲得する（足りなければある分）。他のプレイヤーは -1 Card のトークンを受ける。Attack ではなく、Moat で防げない。
- **Seaway**（コスト 5、AD p.19）: コスト 4 以下の Action を1枚 Supply から獲得し、その山に +1 Buy のトークンを置く。
  - コストは獲得する時の値で、後で変わってもトークンは残る。獲得できる札がなければ、トークンは動かせない。
  - Possession のターンは、獲得が操る人に回り、操られた人は何も獲得していないので、+1 Buy のトークンは動かないと読む（alchemy.md の 8、PO詳細）。
- **Trade**（コスト 5、AD p.19）: 手札を 2 枚まで廃棄し（0 枚でもよい）、廃棄した枚数だけ Silver を獲得する。
- **Lost Arts**（コスト 6、AD p.17）: +1 Action のトークンを Action の Supply の山に置く。
- **Training**（コスト 6、AD p.19）: +1 コインのトークンを Action の Supply の山に置く。
- **Inheritance**（コスト 7、AD p.17）: 下の節。
- **Pathfinding**（コスト 8、AD p.17）: +1 Card のトークンを Action の Supply の山に置く。

## Inheritance（Event）

### 買う時

- コストは 7 コインで、1人がゲームの中で1回だけ買える（IN表、IN詳細、AD p.17）。
- 買うと、Supply の Action で、Command でも Duration でもなく、コストが 4 コイン以下の札を1枚、脇に置き、自分の Estate トークンをその上に置く（IN表、E25表）。勝利点の種別もある Action でもよい（IN詳細、E19表）。AD p.17 の「勝利点でない」は旧い規則である。
- 選ぶのは必須で、選べる札がなければ何も脇に置かない。それでもそのプレイヤーは二度と買えず、自分のターンの Estate は Command の Action になる（使っても何も起きない）（IN詳細）。
- コストに Potion か Debt がある札は選べない。コストを下げる効果は効く（IN詳細）。Supply の外の札は選べない（IN詳細）。
- 脇に置くことは獲得ではない。獲得時の効果も、獲得への Reaction も起きず、このターンの獲得の数にも入らない（IN詳細、AD p.17、PO詳細）。
- 脇に置いた札は、ゲームの終わりにそのプレイヤーの札として数える（IN詳細、AD p.17）。
- Supply の Estate の山の種別は変わらない。山を「Action の山」として読む効果には、Estate の山は入らない（IN詳細）。

### Estate がどう変わるか

- Inheritance を買ったプレイヤーのターンの間、ゲームの全部の Estate（誰の札でも、手札、Supply、廃棄置き場など、どこにあっても）が、Action と Command の種別を足され、使うとその Estate を使ったプレイヤーの、Estate トークンの下の札を、脇に置いたまま使う（IN屋敷、IN表）。AD p.17 の「自分の Estate だけ」は旧い規則である。
- それ以外の時（そのプレイヤーのターンでない時、ゲームの終わりの得点の時）は、Estate は勝利点の札のままである。ゲームの終わりは誰のターンでもないので、全員が買っていても Estate は Action でない（IN詳細）。
- Estate は受け継いだ札の種別も能力（獲得時、Reaction、場にある間、廃棄時など）も得ない。コストは 2 のまま、名前も Estate のまま、勝利点 1 も失わない（IN屋敷）。たとえば、受け継いだ札が Treasure でも Estate を Buy フェイズに使えない（IN屋敷）。
- Estate を使うことと、脇の札を使うことは、どちらも Action の使用に数える。順は Estate、次に脇の札である（IN屋敷 の例 1）。
- 脇の札は場に出ず、自分を動かす指示は失敗する。その意味と注意は Band of Misfits と同じである（IN屋敷 が BM置く を指す）。Estate が場を離れる時期も Band of Misfits と同じで、脇の札が場に出ていたら離れたはずの Clean-up まで残る（IN屋敷 が BM離れ を指す）。
- Estate の脇の札の使用の後に Royal Carriage は呼べない（脇の札は場にない。RC詳細、BM場外）。Estate の使用の後には呼べ、使い直すと脇の札をもう一度使う（RC詳細と IN屋敷 からの読み）。
- 手番でないプレイヤーが、手番のプレイヤーのターンに Estate を使う時（Reaction で Action を使う場合など）は、手番のプレイヤーが Inheritance を買っていれば Estate は Action で、使ったプレイヤー自身の脇の札（なければ何も）を使う。手番のプレイヤーが買っていなければ、使ったプレイヤーが買っていても Estate は Action でない（IN非手番）。M1 の群には、相手のターンに Action を使うカードはない。

### Possession のターン

- 操られたターンは操られた人のターンで、カードの「あなた」は操られた人を指す（PO詳細）。そのため、操られた人が Inheritance を買っていれば、そのターンの Estate は Command の Action で、使うと操られた人の脇の札を使う。決定は操る人が行う（PO詳細と IN屋敷 からの読み。直接書いた出典はない）。
- 脇の札は操られた人のもので、そのターンに動くことはない。脇に置くことは獲得でないので、Possession の獲得の扱いは関係しない（PO詳細）。
