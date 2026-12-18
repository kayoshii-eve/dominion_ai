# Adventures のカード（M1、別の札を使う群と Reserve の札）

Reserve の札の共通の決まり、Ratcatcher、Inheritance、Royal Carriage の今の規則を、私たちの言葉で短く書く。カードの文面は写さない。手元の Adventures のルールブック（2015 年の版、以下 AD）の Inheritance は、2019 年、2022 年、2025 年 2 月のエラッタの前の規則で、Estate が受け継いだ札の能力と種別を得る。今は、Estate が受け継いだ札を脇に置いたまま使う。ユーザーが 2026-12-17 に提供した日本語のドミニオン wiki のページが今の規則である（[ADR 0006](../../adr/0006-current-edition-only.md)）。ページはリポジトリに入れない。

出典の記号は [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号)にある。ほかに、DA p.4 は `sources/rulebooks/text/Dominion-Rules-DarkAges.txt`（2020 年の版）の印刷された p.4、AD p.7、p.8、p.15 は AD の印刷されたページである。モデルと性質は [play-in-place.md](../../design/play-in-place.md)。エンジンは、酒場マットの札を呼ぶこと（`turn::fire`）、Ratcatcher、Royal Carriage とその使い直し（`Step::Replay`）を動かす（下の節）。Inheritance の購入（`BuyAnswer::Event`）と Estate の使用も動かす（Inheritance の節）。

## Reserve の札（共通の決まり）

Ratcatcher の単位（ブランチ `m1/reserve-call`）が書いた。`sources/wiki-jp/` に Ratcatcher のページも Reserve の札だけのページもなかった（2026-12-17、作業の始めと、この節を書き終える前に一覧を読んだ）。そのため、この節と次の節は、2015 年の AD、2020 年の DA、Dominion2nd、Dominion-Alchemy-Rules、Royal Carriage のページ（RC詳細、RCコメント）、Possession のページ（PO詳細）、5つのエラッタのページに拠る。エラッタのページ（2019 年、2022 年、2023 年の追加ターン、2024 年、2025 年 2 月）を「リザーブ」「酒場」「鼠取り」「呼び出」「ターン開始」「ターンの開始」「Reserve」「Tavern」「Ratcatcher」で探した。Ratcatcher と、Reserve の札を呼ぶことの決まりを変える項はなかった。見つかったのは、2019 年のページで消息不明ルールが移動阻止ルールに改名されたこと（E19移動。下の 8）と、2022 年のページの Wine Merchant の酒場マットの効果（Buy フェイズの終わりに誘発する効果の変更で、呼ぶことの決まりではない）だけである。

1. 使うと、指示の一部として、その札を持ち主の酒場マットに置く。プレイヤーはそれぞれ自分の酒場マットを持つ（AD p.5）。
2. 酒場マットの札は場にない。何もせずに何ターンでも残り、Clean-up で捨てない（AD p.5、p.7、RC詳細）。
3. 酒場マットの札は両方のプレイヤーが見る。読み: AD p.5 は表か裏かを書かない。エンジンは前から公開として扱う（[engine-architecture.md](../../design/engine-architecture.md) の「見えるもの」の表）。Q-0025。
4. 呼ぶこと: 札ごとに決まった時に、持ち主は札をマットから場に出してよい（任意）。呼ぶと、区切り線の下の指示に従う。使った時の指示（線の上）は繰り返さない（AD p.5）。呼ぶことは Action を使うことではなく、そのターンに使える Action を減らさない（AD p.5）。使ったことに働く効果は起きない（読み: AD p.5 が呼ぶことと使うことを分ける）。
5. 呼んだ札は場にあり、そのターンの Clean-up で、場のほかの札と一緒に捨てる（AD p.5、p.7、RC詳細）。
6. 同じ時に何枚でも呼べ、同じ種類の2枚もそれぞれ呼べる（AD p.5 の例は、ターンの始めに2枚の Ratcatcher を呼んでから Action を使う）。マットに残る間だけ呼べる。
7. ゲームの終わりに、マットの札は持ち主の札として数える（AD p.5、RC詳細）。Gardens のように持つ札を数える札も数える（読み: AD p.5 はデッキに含めると書く）。
8. 自分を動かす指示（自分を酒場マットに置く）は、使った時からその札が場を離れていれば何もしない。場を離れて戻った札も動かない（DA p.4、E19移動）。そのため、Throne Room で Reserve の札を使うと、1回目に札がマットへ移り、2回目は移動のほかの指示（Ratcatcher なら +1 Card と +1 Action）だけを行う。場にある同じ種類の別の札（呼んだ札など）を代わりに動かすこともない（DA p.4 の、効果が期待する場所にない札を動かせないという決まりからの読み。RCコメント の 2024-11 の書き込みも、使ってマットに移った Royal Carriage と、呼んで場にある Royal Carriage を、移動阻止ルールの上で別の札として扱う）。何もその Throne Room を場に残さないので、そのターンの Clean-up で捨てる（Throne Room が残るのは、使った Duration が残る時である。Seaside2nd p.3）。
9. Possession のターン: 呼べるのは操られた人の酒場マットの札で、呼ぶか、呼んだ札が尋ねることは操る人が決める。呼んだ札は操られた人の札で、Clean-up で操られた人の捨て札に行く。廃棄させる札は Possession の決まりで脇に置き、Clean-up の後に操られた人の捨て札に戻る（Dominion-Alchemy-Rules p.5）。操る人の酒場マットの札は、そのターンに呼べない。どれも読みである。出典はこの読みを支える（操られたターンは操られた人のターンで、操る人がその人の決定を全部行い、カードの「あなた」は操られた人を指す。Dominion-Alchemy-Rules p.5、PO詳細）が、Reserve の札を呼ぶことを名指ししない。Q-0024。

エンジンでの形。

- 使うと `Plan::to_tavern(me)`（`Step::ToTavern`）が、`me` の「この札」（`This::InPlay` の場の記録 `PlayRef`）だけを動かす。記録は札が場を離れると世代が変わるので、古い記録の移動は何もしない（`Zones::apply` の `Move::LeavePlay`）。種類の数では動かさないので、同じ種類の別の札は動かない。「この札」が場の札でない時（`This::Supply`、`This::Aside`）も何もしない。この決まりは、置いたまま使う札の単位（Band of Misfits）がそのまま使う（[play-in-place.md](../../design/play-in-place.md) の「今の宣言では表せない規則」の 4）。
- 窓が酒場マットの札を選ぶと、`turn::fire` が札を呼ぶ。マットから場へ、自分の場の記録を持たせて出し（`Zones::enter_play`）、その `Me` を `Fired::me` に入れてトリガーを動かす。使用の数、`Played` の窓、Action の数は動かさない。呼んだ札の記録は使用中でないので、ほかの場の札と同じく数に落とせる。
- 窓は酒場マットの源に使用済みの印を付けない。印を付けるかは、窓が出したトリガーの区画で決め、手札に同じ種類があるかを読まない。手札を読むと、相手に見える窓の印が、手札に同じ種類があることを示してしまう（テスト `calling_with_a_copy_in_hand_or_none_looks_the_same_to_the_other_player`）。
- 酒場マットは観測で両方に見える（`Zone::Tavern`）。

## Ratcatcher

- コストは 2 コイン、種別は Action と Reserve（`data/cards/adventures/ratcatcher.toml`）。
- 使うと +1 Card、+1 Action、自分を酒場マットに置く（AD p.14）。引いた札は持ち主だけが見る（Dominion2nd p.8）。
- 呼ぶ時: 持ち主のターンの始め。任意である（AD p.5、p.14）。ターンの始めに起きるほかのこと（Caravan の次のターンの引きなど）とは、プレイヤーが選んだ順に行う（AD p.8、p.14）。どのターンでも始めは同じで、Outpost のターンと Possession のターン（上の 9）も含む。
- 呼ぶと、マットから場に出て、手札の札を1枚廃棄する。廃棄は必須で、手札のどの札でもよい（AD p.14）。廃棄した札は両方が見る（廃棄置き場は表向きで、誰でも見てよい。Dominion2nd p.8）。
- 手札が空でも呼べ、何も廃棄しない（Q-0023、出典から答えた）。Ratcatcher の注は手札が空の場合を書かない。AD p.15 の Transmogrify（呼ぶと手札を1枚廃棄する別の Reserve の札）の注は、廃棄する札がない時の続きを書いており、手札が空でも呼べることを前提にしている。Dominion2nd p.4 は、書いたことを全部はできない札も使え、できることだけを行うとする。
- 呼んだ Ratcatcher は、そのターンの Clean-up で場のほかの札と一緒に捨てる（AD p.14）。
- Throne Room で使うと、+1 Card と +1 Action を2回ずつ得て、マットへの移動は1回だけ起きる。Throne Room はそのターンの Clean-up で捨てる（上の 8）。
- テスト（`engine/src/cards/adventures/ratcatcher.rs`）: `ratcatcher_draws_a_card_gives_an_action_and_goes_to_its_owner_s_mat`、`ratcatcher_is_called_at_its_owner_s_next_turn_and_trashes_a_card_from_hand`、`two_ratcatchers_on_the_mat_are_called_one_at_a_time_in_one_window`、`a_ratcatcher_called_with_an_empty_hand_moves_into_play_and_trashes_nothing`、`with_caravan_s_draw_waiting_the_player_orders_the_call_and_the_draw`、`throne_room_moves_its_ratcatcher_to_the_mat_once_and_never_the_called_copy`、`in_a_possessed_turn_the_possessor_calls_from_the_possessed_player_s_mat`、`the_possessor_s_own_mat_offers_nothing_in_the_possessed_turn`、`a_ratcatcher_played_before_an_outpost_turn_is_called_at_its_start`、`a_ratcatcher_on_the_mat_counts_among_its_owner_s_cards_at_the_end`、`a_ratcatcher_on_the_mat_is_counted_once_at_the_end`、見え方の5つ（引いた札、手札に同じ種類があるかないか、廃棄した札、持ち主から見た使用と呼び出し、Possession のターンの両方のプレイヤー）。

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
- Duration でない札を使い直した Royal Carriage は、その札が残る理由を持たないので、呼んだターンの Clean-up で捨てる（RCコメント の 2026-05 の答えと、それに合わせて直した RC詳細。E19持続）。
- Possession のターン: 呼ぶのは操られた人の酒場マットの Royal Carriage で、呼ぶかは操る人が決める（PO詳細 と RC詳細 からの読み。直接書いた出典はない。上の Reserve の札の 9、Q-0024）。
