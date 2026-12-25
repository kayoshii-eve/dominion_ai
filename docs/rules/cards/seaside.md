# Seaside の王国カード（第2版、全27種）

Seaside 第2版の王国カード 27 種の裁定を、カードごとに短く書く。エンジンが動かすのはこのうち Caravan、Outpost、Bazaar、Fishing Village、Merchant Ship、Wharf、Cutpurse、Salvager、Warehouse、Lookout、Sea Chart、Tactician、Sea Witch、Tide Pools、Astrolabe、Haven、Island、Native Village、Treasure Map の 19 種で、ほかの 8 種の項は実装の拠り所になる。

出典は `sources/rulebooks/text/Seaside2nd.txt` と同じ PDF で、ページは PDF のページ順（文字起こしの改ページで数えた番号）である。ルールブックの後の変更と、ルールブックで決まらない点は、ユーザーが提供したか統括が取得した日本語のドミニオン wiki の次のページに従う。どのページもリポジトリには入れない。

2026 年の版（`sources/rulebooks/text/Seaside~Rulebook~English~2026.txt`、以下 SE26）も手元にある。Seaside2nd と読み比べて、規則が違うのは Outpost と Treasury の2つである。Treasury はこの文書の規則と合う。Outpost も合うが、追加ターン中に使った Outpost についての解説の一文だけは、操られたターンの場合にこの文書の規則と答えが違う（下の各項、Q-0018）。ページの並びは Seaside2nd と同じである。

- 追加ターンに関する 2023 年のエラッタ（2025-03-04 の版。以下「エラッタのページ」）: Outpost
- 2026 年 4 月のエラッタ（2026-05-06 の版）: Treasury
- 2025 年 2 月のエラッタ（2026-01-24 の版）: 場を離れた Duration
- 灯台（2026-08-01）、船乗り（2026-07-22）、コルセア（2026-11-11）、封鎖（2026-11-23）、策士（2026-12-20）の各カードのページ
- Possession（2026-11-14 の版）: 操る人が見る札
- 無謀な（2026-10-03 の版）: 「この札」が場にない時の Treasure Map

コストは `data/cards/seaside/` の `[cost]` から取る。効果のコインの数と獲得の上限は文字起こしの文字の層に欠けるので、PDF の 4 ページ目から 6 ページ目の画像で読んだ。カードの文面は写さず、私たちの言葉で書いた。ルールブックで決まらない読みは「仮定」か「読み」と書き、[未決の質問](../open-questions.md) にしたものは ID を添える。

ターンの手順と窓は [turn-structure.md](../turn-structure.md) にある。エンジンが動かすカードのテストは、`engine/src/cards/seaside/<名前>.rs` の `tests` にあり、コメントに確かめたページを書いた。

この版の部品のうち、札を置くマットは Island と Native Village の2種である。トークンを使う札はない。王国の山は 10 枚で、勝利点の Island の山だけは2人戦で 8 枚である（PDF 4 ページ目）。

## 共通の決まり

### Duration と場に残る期間

- Duration は、まだすることが残っている間、Clean-up で捨てない。最後に何かをしたターンの Clean-up まで場に残る（PDF 3 ページ目）。エンジンでは、後の効果か「場に残すだけの項目」を登録した札が、その項目が使い終わるまで保留効果のホストになり、Clean-up で残る。
- することがなくなった Duration は、そのターンの Clean-up で捨てる。手札がない時の Tactician（PDF 3 ページ目、6 ページ目）と、脇に置いた札が Sailor で使われて脇になくなった Blockade（PDF 3 ページ目から 4 ページ目の例）がそうである。獲得できる札がなかった Blockade と、脇に置く札がなかった Haven も同じと読む。
- Throne Room が Duration を2回使うと、Throne Room もその Duration と同じだけ場に残る（PDF 3 ページ目）。残るのは、その Duration を直接使った札だけである。Throne Room が Throne Room を使い、内側の Throne Room が Duration を使った時は、内側の Throne Room だけが Duration と一緒に残り、外側の Throne Room は使ったターンの Clean-up でふつうに捨てる。PDF 3 ページ目は Duration を使った札そのものについて書く。ユーザーが提供した日本語のドミニオン wiki の 2019 年の規則の変更を集めたページ（2025-02-24 の版）の、場に出さずに使った持続カードの節は、持続カードを直接使っていない Throne Room は捨てると書く。Overlord のページ（2026-12-09 の版）と Royal Carriage のページ（2026-12-08 の版）のコメント欄の回答も同じで、今の規則では、別の札を通してだけ場に残る札はない。どのページもリポジトリには入れない。
  - エンジンでは、使われた札の `keeps` に、それを直接使った札（Throne Room）が入る。Clean-up は、保留効果のホストと、ホストの `keeps` の札だけを残す（1段だけで、`keeps` をさらにたどらない。`engine/src/zones.rs` の `Zones::staying`）。
  - 例（テスト `of_two_throne_rooms_only_the_one_that_played_the_caravan_stays`、`throne_room_on_throne_room_on_two_caravans_keeps_the_inner_one_with_both`、`throne_room_on_throne_room_on_village_and_smithy_keeps_nothing`、`throne_room_on_throne_room_on_outpost_keeps_the_inner_one_only`）: Throne Room で Throne Room を使い、Caravan と Village を2回ずつ使うと、Caravan と内側の Throne Room が残る。2枚の Caravan を2回ずつ使うと、2枚の Caravan と内側の Throne Room が残り、次のターンに4枚引く。Village と Smithy なら何も残らない。Outpost と Village なら、Outpost と内側の Throne Room が追加ターンの Clean-up まで残る。
- Sailor は例外である。Sailor で使った Duration がいつまで場に残っても、Sailor は自分を使った次のターンの Clean-up で捨てる（船乗りのページ）。指示を Way などで置き換えた Sailor は、次のターンにすることがないので、使ったターンの Clean-up で捨てる。エンジンで Sailor を実装する時は、Sailor で使った札の `keeps` に Sailor を入れない。
- Royal Carriage で使い直した Duration の残り方は [adventures.md](adventures.md) にある。
- Band of Misfits、Overlord、Inheritance は Duration を選べず、Way of the Mouse の脇の札にも Duration は使えない（[dark_ages.md](dark_ages.md)、[menagerie.md](menagerie.md)、[adventures.md](adventures.md)）。Duration を2回使う手段は、この中では Throne Room と Royal Carriage である。

### 場を離れた Duration

- Duration がターンの終わりに場にないと、その使用で後に残した効果は、ターンの終わりにすべて失う。それまでは働く。Throne Room のように札を使い直す札がターンの終わりに場にない時は、使い直した分の効果を同じように失う（2025 年 2 月のエラッタ）。
- この版の札では次のようになる。
  - Lighthouse: そのターンの終わりまでは Attack の影響を受けず、その後は受ける。次のターンのコインもない（灯台のページ）。
  - Corsair: 次のターンの1枚も、相手の財宝の廃棄もなくなる（コルセアのページ）。
  - Blockade: 脇の札は脇に置かれたままになり、手札に戻らない。相手は Curse を獲得しなくなる。脇の札は持ち主の札として終了時に数える（封鎖のページ）。
  - Caravan と、ほかの Duration の次のターンの効果も失う。Outpost の追加ターンも失うと読む（一般の決まりの当てはめで、Outpost を名指しする出典はない）。
- 使い直した分とは、場の札が Duration を2回目から後に使わせた使用である。1回目の使用は Duration 自身のもので、使い直した札が場を離れても残る。Procession が Caravan を2回使った Throne Room を廃棄すると、次の手札は 7 枚でなく 6 枚である。King's Court でも 6 枚になる。Practice は Event で、場を離れる札ではないので、Practice が2回使った Duration は2回分を残す（[rising_sun.md](rising_sun.md)）。
- 使い直しが重なる時は、その Duration を直接使い直した札だけを見る。
  - 内側の札が場を離れると、内側の札が使い直した分を、内側の札の何回目の使用でしたものでも、全部失う。これはエラッタの文がそのまま言う。Procession が使った Throne Room が Caravan を2枚、2回ずつ使って廃棄されると、2枚は1回分ずつ残り、次の手札は 7 枚になる。
  - 外側の札が場を離れても、何も失わない。これはエラッタの文にはなく、私たちの導きである。外側の札が使い直したのは内側の札で、Duration ではない。Throne Room で Throne Room を使い、2枚の Caravan を2回ずつ使った後で、外側の Throne Room だけが廃棄されると、次の手札は 9 枚のままである。内側の2回目の使用も外側の札の使い直した分と読むと 7 枚になるが、そう読むと、外側の Throne Room を使ったターンの Clean-up でふつうに捨てる上の「Duration と場に残る期間」の例でも、4枚を引けなくなる。
- 場を離れる道は問わない。Procession の廃棄、Way of the Horse と Way of the Butterfly、Night に Crypt の下に置かれる King's Cache、Tiara、Crown（どれも Duration でない Treasure）が、今の札にある。
- 「ターンの終わり」は、だれのターンの終わりでもよいと読む（仮定、[Q-0581](../open-questions.md)）。相手のターンに King's Cache が場から廃棄されると、前の自分のターンに使い直した分は、その相手のターンの終わりに失われる。
- 失った効果しか残らない Duration は、そのターンの Clean-up で捨てると読む（仮定、[Q-0580](../open-questions.md)）。
- Haven の失った使用で脇に置いた札は、どれも脇に置かれたままになる。戻るのは、残った使用が脇に置いたその札である。King's Court が使った Haven が Duchy、Gold、Gold を脇に置き、King's Court が場を離れると、戻るのは Duchy で、Gold は2枚とも残る。Gear と Archive は、失った使用の束が脇に残る。
- エンジンでは、保留効果の登録が、登録した Duration の記録と、それを使い直した札の記録を、組ごとの数と一緒に持つ（`engine/src/state.rs` の `Share` と `GroupEffect`）。Haven の使用は、同じ札を置いた2回も1つの組にまとめない。まとめると、相手に見える組の数から、裏向きの2枚が同じ札だと分かる。どちらかが場を離れた時に印を付け、Clean-up の始めに、印のある分を保留効果から引く（`Pending::next_lost`、`engine/src/turn.rs` の `lose_lasting`）。それまでは働く。
- Way of the Horse と Way of the Butterfly は、王国に Action の Duration と札を使い直す札（Throne Room、King's Court、Royal Carriage、Crown、Specialist）か Event の Practice があると、まだ準備で拒む（`setup.rs`）。エンジンの答えは合っている（テスト `a_duration_sent_back_in_its_second_play_loses_its_effect`）。拒否が残る理由は、自己検査の記録が Duration 自身の戻る場合を数えないことと、外すと古いプールの対局が変わることである。Treasure の Duration は Way で戻せず、Crown と Specialist が戻る場合はテストと自己検査が確かめるので、拒まない。

### 次のターンの始めの効果

- 次のターンの始めにする効果は、持ち主のターンの始めの窓に出る。「してよい」と書いた部分（Sailor の廃棄）のほかは必須である。
- 次のターンは、種類を問わず持ち主の次のターンである。Outpost のターンでも、Possession で操られるターンでもよい。
- 同じ時に働く効果は、持ち主が順を選ぶ。Ratcatcher を呼ぶことも同じ窓に並ぶ。順は結果を変える。例えば Tide Pools の捨て札を、Wharf の引きより先にも後にもできる（PDF 6 ページ目）。
- 同じ効果を何回登録しても1つの項目にまとめ、1回ずつ解決する。どの札を手札に戻すかが違う効果（Haven、Blockade）は、別々に順を選べる。

### 次の自分のターンまで働く効果

- Lighthouse、Monkey、Corsair の効果は、使った時から持ち主の次のターンが始まるまで働く。Blockade の効果は、脇の札が脇にある間働く。
- 使用ごとに別の効果になる。Throne Room で2回使えば、Monkey は1回の獲得で2枚引き、Blockade は2枚を脇に置く。Corsair は2つあっても、廃棄するのは同じ1枚である。
- 持ち主の次のターンが Outpost のターンなら、相手のターンを挟まずに終わる。
- Attack（Blockade、Corsair、Cutpurse、Sea Witch）の影響を受けるかは、使った時に決まる（灯台、コルセア、封鎖のページ）。その時に Moat を見せた相手と、Lighthouse の効果がある相手は、後で働く部分も受けない。使った後に使われた Lighthouse は、前の Attack を打ち消さない。反応の窓は使用ごとに開く（Q-0013）。

### 獲得を見る効果

- Monkey、Blockade、Pirate は、他のプレイヤーの獲得で働く（Pirate は自分の獲得でも）。獲得したその時に働き、獲得させた効果の残りより先に解決する。
- 2人に同時に働くものは、手番のプレイヤーから順に行う（Dominion2nd の PDF 9 ページ目）。
- Possession のターンに操る人へ回った獲得は、操る人の獲得である（[alchemy.md](alchemy.md)）。
- 前のターンやこのターンの獲得を振り返るのは、Smugglers と Treasury である。

### マットと脇の札

- Island マットの札は表向きで、両方が見る。Native Village マットの札と Haven で脇に置いた札は裏向きで、持ち主だけが見る。ただし持ち主のターンを Possession で操る人は、前のターンに置いたものも含めて見る（Dominion-Alchemy-Rules の PDF 5 ページ目、Possession のページ）。Blockade で脇に置いた札は表向きである。
- 脇とマットの札は、手札、山札、捨て札、場のどれでもない。シャッフルにも Clean-up にも加わらず、持ち主の札として終了時の点に数える（Gardens の枚数にも入る）。

### Command の札と Way

- Duration でない Seaside の Action は、Band of Misfits、Overlord、Estate（Inheritance）、Way of the Mouse が、札を場に出さずに使うことがある（選べる条件は各文書）。その時、札が自分を動かす指示は失敗する。該当するのは Island と Treasure Map である。

## カード

- **Astrolabe**（コスト 3、Treasure・Duration、PDF 4 ページ目）: Buy フェイズに財宝として出す。今 +1 購入と +1 コインを得て、次のターンの始めにも +1 購入と +1 コインを得る。次のターンの Clean-up まで場に残る。Throne Room と Royal Carriage は Action の札を扱うので、使えない。獲得したターンの Sailor で使える。まとめて出す財宝（Q-0006）に入れてよいと読む。出して損がなく、決定もないからである。
- **Bazaar**（コスト 5、Action、PDF 4 ページ目）: 1 枚引き、+2 アクション、+1 コイン。
- **Blockade**（コスト 4、Action・Duration・Attack、PDF 4 ページ目、3 ページ目）: 使うと、Supply からコスト 4 以下の札を1枚獲得し、表向きに脇に置く（必須。空の山は選べない）。持ち主の次のターンの始めに、その札を手札に加える。脇の札と同じ名前の札を相手が自分の手番で獲得するたびに、相手は Curse を1枚獲得する。これは札が脇にある間だけ働く。Curse の山が空なら何もない。
  - どの Blockade がどの札を持つかは両方に見える。2枚の Blockade が同じ名前を持てば、1回の獲得で Curse は2枚である。
  - 脇の札が Curse の時は、相手がこうして得た Curse にもまた働き、Curse の山が尽きるまで続く。同じ獲得に働くものの順は獲得する人が選び、Watchtower や Trader の Reaction も使える（封鎖のページ、Q-0061）。
  - 獲得した札が脇に置かれなかった時は、何も続かない（PDF 4 ページ目）。脇の札が Sailor で使われた時も同じである。
  - Possession のターンに使うと、札は操る人の捨て札に行き、脇には何も置かれないと読む（[alchemy.md](alchemy.md) の、獲得が操る人に回る決まり）。
  - 脇への獲得も獲得なので、獲得で働く効果（Sailor、Pirate、相手の Monkey）が働く。
- **Caravan**（コスト 4、Action・Duration、PDF 4 ページ目、3 ページ目）: 使うと1枚引き、+1 アクション。持ち主の次のターンの始めに1枚引く。その時に引く札は持ち主だけが知る（Possession のターンなら操る人も知る）。引く札がなくても場に残り、次のターンに何も引かずに、そのターンの Clean-up で捨てる。これは読みである。PDF 3 ページ目の Tactician の例は、次のターンの効果が条件で消えた時だけ札を捨てる。Caravan の次のターンの1枚には条件がないので、することが残っていると読んだ（テスト `caravan_with_nothing_to_draw_still_stays_for_its_next_turn`）。Throne Room で使うと、今2枚、次のターンに2枚引き、Throne Room も残る。
- **Corsair**（コスト 5、Action・Duration・Attack、PDF 4 ページ目）: 使うと +2 コイン。次のターンの始めに1枚引く。それまで、他のプレイヤーは、ターンごとに最初に使う Silver か Gold を廃棄する（必須）。合わせて1枚で、Silver と Gold を1枚ずつではない。
  - 廃棄は、その Silver や Gold の使用をすべて解決した後で起きるので、コインは出る（PDF 4 ページ目、コルセアのページ）。使用の後に働くほかの効果（Merchant など）との順は、その財宝を使ったプレイヤーが選ぶ。廃棄されても、それらの効果は働き、同じ札を繰り返し使う効果の次の使用も行う（コルセアのページ）。廃棄は両方が知る。
  - 影響を受けない相手の財宝は廃棄しない。まとめて出す途中でも同じように働く。
  - 複数の Corsair は、同じ1枚を指すので、廃棄は増えない。
- **Cutpurse**（コスト 4、Action・Attack、PDF 4 ページ目）: 先に +2 コイン。相手は Copper を1枚捨てる（必須）。Copper がなければ、手札を全部見せる。影響を受けない相手は、捨てることも見せることもしない。
- **Fishing Village**（コスト 3、Action・Duration、PDF 4 ページ目、3 ページ目）: 使うと +2 アクションと +1 コイン。次のターンの始めに +1 アクションと +1 コイン。
- **Haven**（コスト 2、Action・Duration、PDF 4 ページ目）: 1 枚引き、+1 アクション。その後、手札から1枚を裏向きに脇に置く（手札があれば必須。引いた札でもよい）。次のターンの始めに手札に戻す。
  - 持ち主はその札を見られる。相手には、札があることと枚数だけが見える（Possession の操る人は上の「マットと脇の札」）。
  - Throne Room で使うと、合わせて2枚を脇に置く。手札が尽きれば置ける分だけである。
  - 次のターンの効果が失われた使用（場にない Throne Room の2回目）でも脇に置き、その札は対局の終わりまで戻らない（読み、Q-0066）。
- **Island**（コスト 4、Action・Victory、PDF 4 ページ目）: 2 点。使うと、この札と手札の札1枚を、持ち主の Island マットに置く。手札があれば1枚置くのは必須で、どの種類でもよい。手札がなければ Island だけを置く。
  - マットの札は終了時まで戻らない。終了時には持ち主の札として数える。
  - Throne Room で使うと、2回目は Island がもう場にないので、手札の札だけを置く。マットに行くのは、Island 1枚と手札の札2枚である（PDF 4 ページ目）。
  - Command の札か Estate が使った時は、手札の札だけを置く。
- **Lighthouse**（コスト 2、Action・Duration、PDF 4 ページ目）: +1 アクション、+1 コイン。次のターンの始めに +1 コイン。それまで、他のプレイヤーが使う Attack は持ち主に影響しない。持ち主が望んでも受ける形にはできない。
  - 影響を受けなくても、Attack に対する Reaction は使える（PDF 4 ページ目）。
  - Attack を使った人の取り分（Cutpurse の +2 コインなど）は止めない。
  - 保護は使用から出るもので、札が場にあることからは出ない。指示が置き換えられた使用（Way、Enchantress）では、保護も次のターンのコインもない（灯台のページ）。
  - Possession と Smugglers は Attack でないので、止めない。
- **Lookout**（コスト 3、Action、PDF 4 ページ目）: +1 アクション。山札の上 3 枚を見て、1枚を廃棄し、次に残りから1枚を捨て、最後の1枚を山札の上に戻す。順はこのとおりで、どれも必須である。
  - 山札と捨て札を合わせて2枚なら廃棄と捨てるまで、1枚なら廃棄だけ、なければ何もしない（PDF 4 ページ目）。
  - 見た札と戻した札は持ち主だけが知る。廃棄した札と捨てた札は公開される。
  - 廃棄で働く効果が引く時は、見ている残りの札の下の札を引く（[turn-structure.md](../turn-structure.md) の W10、Q-0141）。
- **Merchant Ship**（コスト 5、Action・Duration、PDF 5 ページ目、3 ページ目）: 使うと +2 コイン。次のターンの始めに +2 コイン。
- **Monkey**（コスト 3、Action・Duration、PDF 5 ページ目）: 持ち主の次のターンまで、右隣のプレイヤー（2人戦では相手）が札を獲得するたびに、1枚引く（必須）。次のターンの始めに1枚引く。
  - 持ち主のターン中の相手の獲得（自分の Sea Witch が配る Curse など）でも引く（PDF 5 ページ目）。
  - 使う前の獲得は数えない。
  - Attack でないので、相手は反応できない。引いた札は持ち主だけが知る。
  - 引く札がなければ何も引かず、効果は続く。
- **Native Village**（コスト 2、Action、PDF 5 ページ目）: +2 アクション。次のどちらかを選ぶ（必須）: 山札の一番上の札を見ずに裏向きでマットに置く。マットの札を全部手札に加える。
  - どちらも、山札やマットが空でも選べる。札を見てから選ぶことはできない。
  - 置いた札は持ち主が知り、いつでも見られる（Possession の操る人も見る。上の「マットと脇の札」）。相手には、どちらを選んだかと枚数が見える（読み、Q-0064）。手札に加えた札も相手には分からない。
  - Throne Room で使うと、選択を2回別々に行う。置いた札を2回目に手札に加えてもよい。
  - 終了時にマットの札は持ち主の札として数える。
- **Outpost**（コスト 5、Action・Duration、PDF 5 ページ目、3 ページ目）: 効果は 2023 年 9 月のエラッタで変わった。今の版は SE26 の p.5 とエラッタのページが書き、Seaside2nd（2022 年の版）はその前の版である。リポジトリは現行版だけを実装する（ADR 0006）。
  - 使うと、このターンの Clean-up で3枚だけ引く。追加ターンが来るかどうかによらない。そして、このターンの後に追加ターンを1回予約する。そのターンが、そのプレイヤーの3回続けてのターンになる時は行わない（エラッタのページ）。続けてのターンは、ターンが行われる順で数え、Possession のターンは操られた人のターンに数える。判定は、待っている追加ターンを取る時に行う（SE26 p.5、[turn-structure.md](../turn-structure.md) の手順 1.2）。
  - 前の版との違い: Seaside2nd の PDF 5 ページ目は、そのターンに初めて使った Outpost で、前のターンが他のプレイヤーのものだった時だけ、3枚の手札と追加ターンを与えた。今は、条件が合わない時も手札は3枚になる。そのターンの2枚目の Outpost も3枚にするが、その追加ターンは必ず3回続けてのターンになるので、追加ターンは1回である（Throne Room で使っても同じ）。
  - 2人戦で Outpost と Possession だけなら、Outpost の追加ターンは、使ったターンの前のターンが他のプレイヤーのものだった時に限って、しかも使ったターンのすぐ次に行われる。それ以外の時は、取る時にすぐ外れる（型のテスト `an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s`、`engine/src/turn.rs`）。そのため、自分の追加ターン（Outpost のターン、Possession のターン）の直後の自分のターンで使った Outpost は、追加ターンを与えず、次の手札だけを3枚にする。操られたターンで使った Outpost は、前のターンが操る人のものなので追加ターンを与える（Dominion-Alchemy-Rules の PDF 5 ページ目とも合う）。SE26 の p.5 の解説は、追加ターンの条件を、そのプレイヤーが直前の2ターンを続けて行っていないこととして書き、この答えと合う。ただし同じ解説と Possession のページの脚注は、追加ターン中に使った Outpost は追加ターンを与えないとまとめて書く。操られたターンの場合だけ答えが違い、エンジンは札の「3回続けては行わない」という条件とエラッタのページに従う（Q-0018）。
  - 追加ターンは手札の枚数のほかは普通のターンで、同点の判定に数えない（PDF 5 ページ目）。ゲームが終わるターンに使っても、追加ターンは行わない（Dominion-Alchemy-Rules の PDF 6 ページ目）。
  - 場に残るか: 追加ターンが来る Outpost（そのターンの最初の Outpost で、前のターンが他のプレイヤーのもの）は、追加ターンが始まるまで場に残す項目を持ち、追加ターンの Clean-up で捨てる（PDF 3 ページ目の Duration の決まりからの読み、Q-0016）。追加ターンが来ない Outpost（そのターンの2枚目、続けてのターンの中で使ったもの）は、後のターンにすることがないので、そのターンの Clean-up で捨てる（同じ読み）。Throne Room で使うと、Throne Room も追加ターンの Clean-up まで残る。
  - テスト（`engine/src/cards/seaside/outpost.rs`、`engine/src/cards/alchemy/possession.rs`）: `outpost_gives_an_extra_turn_with_a_hand_of_three`、`outpost_in_the_turn_after_its_player_s_own_turn_gives_no_turn_but_a_hand_of_three`、`of_two_outposts_in_one_turn_only_the_first_stays`、`a_second_outpost_play_in_one_turn_does_nothing_more`（Throne Room）、`outpost_in_the_turn_after_a_possessed_turn_gives_no_turn_but_a_hand_of_three`、`outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own`、`an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`。
- **Pirate**（コスト 5、Action・Duration・Reaction、PDF 5 ページ目）: 次のターンの始めに、Supply からコスト 6 以下の財宝を1枚、手札に獲得する（対象があれば必須。どれにするかは持ち主が選ぶ）。
  - Reaction: どのプレイヤーが財宝を獲得した時も、手札の Pirate を使ってよい。使うと場に出る。Action は使わない。自分のどのフェイズでも、相手のターンでも使える。
  - 手札に2枚あれば、ルール上は同じ獲得に2枚とも使える。手札の札はそれぞれが反応し、Reaction は1枚ずつ使うからである（Dominion2nd の PDF 6 ページ目、Q-0005 の回答）。今のエンジンの窓は、Reaction を種類ごとに1回しか選ばせないので（[turn-structure.md](../turn-structure.md) の W4）、2枚目を選べない。Pirate を実装する時は、Pirate を W4 から外す。
  - 相手のターンに使った Pirate は、持ち主の次に来るターンに財宝を獲得する（PDF 5 ページ目）。自分のターンに使った時は、始めの窓の中で使った場合を含め、今のターンではなく次のターンと読む。
  - Pirate の獲得も財宝の獲得なので、両方の手札の Pirate がまた使える。
  - 獲得した札は公開され、手札にあることを相手も知る。
  - Throne Room で手札から Action として使うと、次のターンに2枚獲得する。
- **Sailor**（コスト 4、Action・Duration、PDF 5 ページ目、3 ページ目、4 ページ目）: +1 アクション。このターンに1回、Duration を獲得した時、それを使ってよい。次のターンの始めに +2 コインを得て、手札の札を1枚廃棄してよい。
  - 獲得の仕方は問わない（購入、Workshop、Blockade など）。使う時は、獲得先（捨て札、手札、山札の上、脇）から場に出し、Action は使わない。使わないことを選べる。
  - 同じ獲得で働くほかの効果との順は、獲得した人が選ぶ。先にほかの効果が獲得した札を動かすと、Sailor では使えない。Sailor で先に使うと、札を動かす後の効果は失敗する。札を動かさない効果は、そのまま働く（船乗りのページ）。
  - 最初の Duration の獲得で使わなかった時は、同じターンの後の獲得で使ってよいと読む（Q-0060）。
  - Sailor を2回使うと（Throne Room も含む）、獲得した Duration を2枚まで使える。同じ獲得の札を2回は使えない（PDF 5 ページ目）。
  - Buy フェイズの獲得でも使える。使った札の +アクションで、Buy フェイズに Action を使えるようにはならない。引いた財宝は、まだ何も買っていなければ出せる（PDF 5 ページ目）。
  - 使う権利はこのターンだけで、Sailor を使う前の獲得には働かない。
- **Salvager**（コスト 4、Action、PDF 5 ページ目）: +1 購入。手札から1枚を廃棄し（手札があれば必須）、その時点のコストのコインの数だけコインを得る。コストの Potion と Debt の分は何も得ない。手札がなければ +1 購入だけである。
- **Sea Chart**（コスト 3、Action、PDF 5 ページ目）: 1 枚引き、+1 アクション。山札の一番上の札を公開し、同じ名前の札が自分の場にあれば手札に加える。なければ山札の上に残す。決定はない。
  - 場の札には、使った Sea Chart と、前のターンから残る Duration を含む（PDF 5 ページ目）。脇やマットの札は含まない。
  - Command の札が Supply の Sea Chart を使った時、Supply の札は場にない。
  - 公開した札と、その行き先は両方が知る。
- **Sea Witch**（コスト 5、Action・Duration・Attack、PDF 6 ページ目）: 使うと2枚引き、相手は Curse を1枚獲得する。次のターンの始めに2枚引いた後、手札から2枚を一度に捨てる（必須。手札が足りなければ全部）。
  - 影響を受けない相手は Curse を得ないだけで、持ち主の引きと次のターンの効果は変わらない。
  - Curse の山が空でも2枚引き、場に残る。
  - 一度に捨てる札は、相手には枚数と一番上だけが見える（Q-0009）。
- **Smugglers**（コスト 3、Action、PDF 6 ページ目）: 右隣のプレイヤー（2人戦では相手）が直近の自分のターンに獲得した札のうち、今のコストが 6 以下のものを1種選び、同じ名前の札を Supply から獲得する（対象があれば必須）。
  - 自分が続けてターンを行っていても、相手の一番新しいターンを見る。相手のターンがまだなければ何もない。
  - 相手が買った札に限らず、どう獲得した札でもよい。相手がその後で手放していてもよい。
  - Supply にある札だけを獲得できる。Spoils のように Supply にないものや、空の山の札は選べない。Potion や Debt のあるコストは、コインだけの 6 以下に入らない。
  - 相手が自分のターンでない時に獲得した札は数えない。相手の Possession のターンに回った獲得は操る人のものなので、相手は何も獲得していない。
  - Attack でないので、Moat と Lighthouse は止めない。
- **Tactician**（コスト 5、Action・Duration、PDF 6 ページ目、3 ページ目）: 手札が1枚以上あれば、手札を全部一度に捨てる。次のターンの始めに5枚引き、+1 アクション、+1 購入。手札がなければ何もせず、そのターンの Clean-up で捨てる。
  - Throne Room で使うと、1回目で手札を全部捨てるので、ふつうは2回目に手札がなく、次のターンの効果は1回分である。2回目の時に手札があれば（捨てた時の Reaction で引いた時など）、それも捨てて、もう1回分を得る（策士のページ）。どちらでも Throne Room は Tactician と一緒に残る。
  - Sailor で Buy フェイズに使えば、残りの手札を捨てる（PDF 3 ページ目の例）。
  - 捨てた札は、相手には枚数と一番上だけが見える（Q-0009）。
- **Tide Pools**（コスト 4、Action・Duration、PDF 6 ページ目）: 使うと3枚引き、+1 アクション。次のターンの始めに、手札から2枚を一度に捨てる（必須。1枚ならそれを捨て、なければ何もしない）。相手には枚数と一番上だけが見える（Q-0009）。2回分は別々の2回で、他の始めの効果を間に入れられる。
- **Treasure Map**（コスト 4、Action、PDF 6 ページ目）: この札と、手札の Treasure Map 1枚を廃棄する（手札にあれば必須）。2枚とも廃棄できた時だけ、Gold 4 枚を山札の上に獲得する。Gold が足りなければ残っている分だけである。
  - 手札にもう1枚がなければ、この札だけを廃棄して終わる。
  - Throne Room で使うと、2回目はこの札がもう場にないので、2枚を廃棄したことにならず、Gold を得ない（PDF 6 ページ目）。手札に Treasure Map があれば、2回目もそれは廃棄すると読む。「無謀な」のページが直接書くのは Reckless の場合で、Throne Room への当てはめは推測である（Q-0065）。
  - Command の札か Estate が使った時は、手札の Treasure Map だけを廃棄し、Gold を得ない。
  - 廃棄と獲得は両方が知る。
- **Treasury**（コスト 5、Action、SE26 p.6、2026 年 4 月のエラッタ）: 1 枚引き、+1 アクション、+1 コイン。この札を場から捨てる時、このターンの Buy フェイズに勝利点カードを獲得していなければ、山札の上に置いてよい（札ごとに任意）。
  - 働くのは場から捨てる時（ふつうは Clean-up で、次の手札を引く前）である。
  - Buy フェイズが2回あるターンは、どちらかで勝利点を獲得していれば置けない。Buy フェイズの外の獲得（Action フェイズの Smugglers など）は妨げない。
  - 捨てる時の能力なので、Way を使った Treasury でも働く。Command の札や Estate がこの札を使っても、それらは Treasury として捨てられないので働かない。
  - 置いた札は両方が知る。
- **Warehouse**（コスト 3、Action、PDF 6 ページ目）: 3 枚引き、+1 アクション。その後、手札から3枚を一度に捨てる（必須）。引けた札が 3 枚より少なくても3枚を捨てる（PDF 6 ページ目）。手札が 3 枚より少なければ全部捨てる。相手には枚数と一番上だけが見える（Q-0009）。
- **Wharf**（コスト 5、Action・Duration、PDF 6 ページ目、3 ページ目）: 使うと2枚引き、+1 購入。次のターンの始めに2枚引き、+1 購入。
