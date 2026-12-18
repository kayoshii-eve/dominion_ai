# ターンの手順（M1）

エンジンが1つのターンを進める手順を、番号を振って書く。各手順に、開く窓と、その時点を書く。カーネルの単位は、この文書からテストを作る。ルールは私たちの言葉で書き、出典はルールブックのファイル名と PDF のページで示す（ページは文字起こしの改ページで数えた番号）。仮定に頼る手順には「仮定」と書き、[未決の質問](open-questions.md) の ID を添える。

エンジンの型との対応は [docs/design/engine-architecture.md](../design/engine-architecture.md) と `engine/src/turn.rs` にある。

実行のループの単位（ブランチ `m1/kernel-loop`）で、準備が受け入れる 12 種のカード（基本カード 7 種と、Village、Smithy、Festival、Laboratory、Market）について、手順 1 から 11 と窓を開く時点を書いて動かした。基本セットの単位（ブランチ `m1/base-set`）で、準備は基本セットの王国カード 26 種を全部受け入れ、窓の源のうち手札の札のトリガー（Moat）と保留効果（Merchant）の解決、Attack の相手のループ、札が別の札を使うこと（Throne Room、Vassal）を動かした。試金石の第1群の単位（ブランチ `m1/probe-turns`）で、準備は Caravan、Outpost、Possession と、Possession が要る Potion の山を受け入れ、場に残る札（Duration）、ターンの始めの窓の保留効果、追加ターンの列、Possession のターンを動かした。確かめたテストの名前を、該当する手順の後に「テスト」として書いた。テストは `cd engine && cargo test --locked` で動く。Ratcatcher の単位（ブランチ `m1/reserve-call`）で、準備は Ratcatcher を受け入れ、酒場マットの札を呼ぶこと（手順 2.3）と、Clean-up での酒場マットの扱い（手順 10.2、10.3）を動かした。準備はそれ以外のカードを名指しして拒む（テスト `setup_refuses_every_card_the_loop_does_not_run_by_name`）。そのため、ランドスケープと State の源、Royal Carriage の呼び出し、Event、Debt、Night の札、Way、Trait は、書いた形のまま動かしていない。カードごとの裁定は [cards/dominion.md](cards/dominion.md)、[cards/seaside.md](cards/seaside.md)、[cards/alchemy.md](cards/alchemy.md)、[cards/adventures.md](cards/adventures.md) にある。

## 窓の決まり

窓は、同じ時点で働くトリガーと保留効果を並べ、どれから解決するかを選ぶ場である。

- W1. 1人のプレイヤーに同時に起きることは、そのプレイヤーが順を選ぶ。必須のものがあっても同じである。必須のものが残る間は Stop を出さない（Dominion2nd の PDF 9 ページ目）。
- W2. 2人に同時に起きることは、手番のプレイヤーから順に行う（Dominion2nd の PDF 9 ページ目）。
- W3. 候補は窓が上に来るたびに状態から数え直す。候補は次のとおり。
  - 手札、場、酒場マットの札のトリガー（`Live`）。印の持ち主の Estate は、受け継いだカードのトリガーを持つ（Dominion-Adventures-Rules の PDF 17 ページ目）。
  - ランドスケープのトリガー（Tomb、Dominion-Empires-Rules の PDF 14 ページ目）。
  - プレイヤーが持つ State のトリガー（Deluded、Envious、Dominion-Nocturne-Rules の PDF 10 ページ目）。
  - その時点を待つ保留効果のうち、フレームを持ち、その出来事を望むもの。場に残すだけの項目は候補にならない（Outpost、Seaside2nd の PDF 5 ページ目）。
- W4. 手札の Reaction は、1つの窓で種類ごとに1回だけ選べる。仮定（Q-0005）。Reaction は1枚ずつ使う（Dominion2nd の PDF 6 ページ目）。Attack の使用ごとに窓が開くので、Throne Room で2回使われた Attack には、どちらの使用にも見せられる（同 13 ページ目）。テスト `two_moats_are_offered_once_to_one_attack`、`throne_room_on_militia_attacks_twice_and_moat_answers_each_play`。
- W5. 酒場マットの札は、使用済みの印を付けない。呼ぶとマットを離れるので、マットの枚数だけ呼べる（Dominion-Adventures-Rules の PDF 5 ページ目）。印を付けるかは窓が出したトリガーの区画で決め、手札に同じ種類があるかは読まない。テスト `two_ratcatchers_on_the_mat_are_called_one_at_a_time_in_one_window`、`calling_with_a_copy_in_hand_or_none_looks_the_same_to_the_other_player`。
- W6. 保留効果は、選ぶと1つ分だけ解決し、数が1つ減る。テスト `two_merchants_add_two_coins_to_the_first_silver`。
- W7. 候補のない窓は、Stop も出さずに閉じる。決定にならず、呼び出し側には見えない。候補が全部任意の時だけ Stop を出す。必須の候補だけの窓は、`auto_single` が無効なら手が1つでも決定として返る（テスト `merchants_coin_is_a_required_effect_of_the_silvers_window`）。
- W8. 何枚かを一度に動かす手順（`discard_selected`、`trash_selected`）は、その時点に働きうるもの（その時点のトリガーを持つ種類、ランドスケープ、持たれた State、その時点を待つ保留効果）が対局にある時だけ、札ごとの窓を開く。ない時の窓は、開いてもすぐ閉じる（W7）。札ごとの窓を毎回積むと、1回の移動が札の枚数だけフレームを積み、準備の上限を導けない。基本セットにはこれらの時点で働くものがないので、基本セットの対局では開かない。

## エンジンが自分で答える決定

- A1. `Rules::auto_single` が有効な時、エンジンは合法手が1つの決定に自分で答え、呼び出し側に返さない。ただし、あるターンに呼び出し側へ返した決定が1つもなければ、次のターンの最初の決定は、合法手が1つでも返す。どのターンにも Action フェイズの決定があるので、`step` は2ターン以内に必ず戻る。両方のプレイヤーのどの決定にも手が1つしかない対局（Chapel で山札を空にし、0 コインで買える山が尽きた時など）でも止まらずに戻る。この決まりは状態（`Turn::returned` と `Turn::return_first`）だけで決まるので、シードと記録した手からの再生は変わらない。テスト `a_game_of_forced_choices_returns_to_the_caller_and_replays`。この規則は、2026-12-16 にユーザーが、書いてあるとおりでよいと確かめた。
  - 追加ターン（Outpost のターンと Possession のターン）も1つのターンとして数える。「決定を1つも返さなかったターン」は、種類を問わず直前のターンで、Possession のターンでは、操る人に返した決定もそのターンに返した決定に入る。返す決定は、そのターンの決定の actor（Possession のターンなら操る人）が受け取る。どのターンにも Action フェイズの決定があるので、2ターン以内に戻ることは変わらない。テスト `a_turn_after_a_possessed_turn_that_returned_nothing_returns_its_first_decision`（札のない Possession のターンの後、操られた人の普通のターンの最初の決定が、手が Stop だけでも返る）、`a_possessed_turn_after_a_turn_that_returned_nothing_returns_its_first_decision_to_the_possessor`（何も返さなかった Outpost のターンの後、Possession のターンの最初の決定が、手が Stop だけでも操る人に返る）、`a_turn_after_an_outpost_turn_that_returned_nothing_returns_its_first_decision`。

## 山札から札を取る時

- D1. 引く、見る、公開する、捨てる、廃棄する、手札に移す動詞で、山札が足りない時は、先に山札に残る位置の種類を全部固定する。次に、捨て札をシャッフルしてその下の位置にする。その後で動詞を行う。それでも足りなければ、ある分だけで行う（Dominion2nd の PDF 8 ページ目）。
- D2. シャッフルは `Shuffle` の窓を開く。M1 でこの窓を使うカードはない（G1 の決まりで、引く手順の途中でも止まれる形にした）。
- D3. 山札が空でも、札を取る必要が出るまではシャッフルしない。空の山札の上に札を置くと、それが山札の全部になる（Dominion2nd の PDF 8 ページ目）。
- D4. エンジンでは、引く手順は、山札の枚数が引く枚数より少なく、捨て札に札がある時、引く前にシャッフルし、シャッフルの窓を開き、その後で引く（D1）。シャッフルしても足りなければ、ある分だけ引く。テスト `cleanup_discards_hand_and_play_and_draws_five`。

## ターン

1. 次のターンを決める。
   1. ゲームが終わっていれば、ターンを行わない。追加ターンも行わない（Dominion-Alchemy-Rules の PDF 6 ページ目）。
   2. 追加ターンの列に項目があれば、直前のターンのプレイヤーの項目を予約された順に見て、なければ相手の項目を予約された順に見る。見た項目は列から外し、2023 年のエラッタの制限で行えないものは行わずに次を見て、行えるものがあればそのターンを行う。制限は、Outpost のターンなら、それがそのプレイヤーの3回続けてのターンになる時（直前のターンとその前のターンがどちらもそのプレイヤーのもの）、Possession のターンなら、それがそのプレイヤーの2回続けての追加ターンになる時（直前のターンがそのプレイヤーの追加ターン）である。間に相手のターンがあれば続きは切れる（Possession では読み、Q-0017）。出典は日本語のドミニオン wiki の2つのページ（Possession のページ、2026-11-14 の版。追加ターンに関する 2023 年のエラッタのページ、2025-03-04 の版。どちらもユーザーが提供）。2つのページは、待っている追加ターンを直前のターンのプレイヤーのものから行い、1人に複数あればその人が選ぶとする。2人戦で Outpost と Possession だけなら、その人がどの順を選んでも行うターンは同じで、エンジンは予約された順で選ぶ。Q-0011 のユーザーの回答（全部を予約された順に行う）は、Outpost の 2023 年の制限があると違うターンを選ぶので、ページの決まりに従い、違いを報告した（Q-0011）。テスト `the_queue_takes_the_turn_the_page_s_rule_takes`、`the_queue_leaves_untaken_the_turns_the_errata_do_not_allow`、`a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken`、`possessed_turns_of_the_two_players_may_follow_each_other`、`an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`。
   3. 列が空なら、最後の通常のターンのプレイヤーの次のプレイヤーが、通常のターンを行う（Dominion2nd の PDF 4 ページ目）。エンジンは、通常のターンの数が少ない方のプレイヤーを選び、同じなら P0 を選ぶ。
   4. 最初のターンは P0 が行う。ルールブックは最初のプレイヤーを無作為に選ぶ（Dominion2nd の PDF 4 ページ目）。どのエージェントを P0 に座らせるかを、呼び出し側が無作為に決める。テスト `starting_decks_and_first_hands`。
   5. Possession のターンなら、決定は相手が行い、獲得は相手の捨て札に行く。操る人は、操られた人の手札、そのターンに引いた札と動いた札、カードの効果で見た札（Sentry の山札の上、Harbinger で調べる捨て札）、Clean-up で引いた次の手札を見る（Dominion-Alchemy-Rules の PDF 5 ページ目、3 ページ目の例）。それ以外（前のターンまでに操られた人だけが見た札、効果で見ない捨て札の中身）は見ない（Q-0010 のユーザーの回答、選択肢 A）。カードごとの今の規則は [cards/alchemy.md](cards/alchemy.md) にある。テスト `possession_gives_a_turn_after_this_one_that_the_possessor_decides`、`the_possessor_sees_the_next_hand_drawn_in_the_clean_up`、`the_possessor_sees_the_discard_pile_harbinger_looks_through`。
2. ターンの始め。
   1. このターンの印（`Flag`）と、種類ごとの使用の数を消す。
   2. このプレイヤーの、場に残すだけの保留項目を消す（追加ターンが来る Outpost は、次のターンの始めまで場に残る。Seaside2nd の PDF 3 ページ目、5 ページ目、Q-0016）。
   3. ターンの始めの窓（`StartOfTurn`）を開く。Duration の次のターンの効果（Caravan、Seaside2nd の PDF 3 ページ目、4 ページ目）と、このターンのプレイヤーの酒場マットの札を呼ぶこと（Ratcatcher、Dominion-Adventures-Rules の PDF 5 ページ目、14 ページ目）が並ぶ。呼ぶのは任意で、呼ぶと札はマットから場に出て、区切り線の下の指示に従う。呼ぶことは使うことでなく、Action も使用の数も変えない（同 5 ページ目）。Possession のターンは、操られた人のマットの札を操る人が呼ぶ（読み、Q-0024）。窓の決まり W1、W3、W5。窓に並ぶのはこのターンのプレイヤーの保留効果だけで、同じ効果の何回分かは1つの候補になり、1回ずつ解決する。次のターンの効果は必須なので Stop はない。このターンは種類を問わず持ち主のターンで、Outpost のターンと Possession のターンも含む。テスト `the_start_of_turn_draw_is_required_and_offered_to_its_owner_only`、`two_caravans_draw_two_cards_next_turn_one_at_a_time`、`each_start_of_turn_window_takes_its_own_player_s_entry`、`caravan_in_an_outpost_turn`、`caravan_in_a_possessed_turn_draws_for_the_possessed_player_next_turn`、`ratcatcher_is_called_at_its_owner_s_next_turn_and_trashes_a_card_from_hand`、`with_caravan_s_draw_waiting_the_player_orders_the_call_and_the_draw`、`in_a_possessed_turn_the_possessor_calls_from_the_possessed_player_s_mat`、`a_ratcatcher_played_before_an_outpost_turn_is_called_at_its_start`。
3. Action フェイズ。Action が 1 以上ある間、手札の Action を1枚使うか、Stop を選ぶ。使うと Action が1つ減り、手順 7 で使う（Dominion2nd の PDF 4 ページ目、7 ページ目）。Stop で手順 4 に進む。Action が 0 か、手札に Action がなければ、選べるのは Stop だけになる。テスト `the_action_decision`、`actions_buys_and_coins_over_a_turn`。
4. Buy フェイズの始めの窓（`BuyPhaseStart`）を、Action フェイズが終わった時、最初の財宝の決定より前に開く。Deluded と Envious はここで返され、このターンの決まりになる。財宝を出すのは Buy フェイズの中なので、Envious は全部の Silver と Gold に効く（Dominion-Nocturne-Rules の PDF 10 ページ目、Dominion2nd の PDF 5 ページ目）。
5. 財宝。手札の財宝を1枚ずつ出すか、自動で出してよい財宝をまとめて出すか、Stop を選ぶ（Dominion2nd の PDF 5 ページ目、Q-0006 のユーザーの決定）。出した財宝は手順 7 で使う。何かを買った後は、財宝を出せない（Dominion2nd の PDF 5 ページ目、Event については Dominion-Adventures-Rules の PDF 5 ページ目）。まとめて出すモードは、自動で出してよい財宝のうち種類の番号の最も小さいものを1枚ずつ、なくなるまで使い、その後で財宝の決定に戻る。手札に残るのは、自動で出してはいけない財宝だけである。テスト `the_treasure_decision`、`play_all_plays_exactly_the_treasures_marked_safe`。
6. 購入。Buy が 1 以上ある間、Supply の札（山に札が残り、コインで払えるもの）か Event を買うか、Debt を返すか、Stop を選ぶ（Dominion2nd の PDF 5 ページ目、Dominion-Adventures-Rules の PDF 5 ページ目、Dominion-Empires-Rules の PDF 4 ページ目）。Debt があると買えない。Deluded の印がある間は Action を買えない（Dominion-Nocturne-Rules の PDF 10 ページ目）。買った札は手順 8 で獲得する。Event は一度だけのものがある（Inheritance、Dominion-Adventures-Rules の PDF 17 ページ目）。買うと、Buy が1つとコストの分のコインが減る。テスト `the_buy_decision`、`actions_buys_and_coins_over_a_turn`。
7. 1回の使用（Action、財宝、Night の札、カードが別の札を使う時も同じ）。
   1. 札が場に出る（Dominion2nd の PDF 8 ページ目）。種類ごとの使用の数を1つ増やす。
   2. Attack なら、他のプレイヤーごとに Attack の窓（`AttackPlayed`）を、効果の前に開く（Dominion2nd の PDF 13 ページ目）。そこで反応したプレイヤーは、この使用について影響を受けない印を得る。印は使用ごとに消すので、同じ札の2回目の使用には効かない。Attack の相手のループは印のあるプレイヤーを飛ばす。窓の決まり W2、W4。テスト `moat_against_each_attack_shown_and_not_shown`、`throne_room_on_militia_attacks_twice_and_moat_answers_each_play`。
   3. 使った時の窓（`Played`）を開く（Merchant の Silver、Dominion2nd の PDF 13 ページ目）。テスト `merchant_adds_a_coin_to_the_first_silver_only`。
   4. Way が王国にあれば、札の指示の代わりに Way を使うかを選ぶ（Dominion-Menagerie-Rules の PDF 3 ページ目、14 ページ目）。
   5. 指示を書いた順にたどる（Dominion2nd の PDF 8 ページ目）。Trait が指示を2回たどらせる時は、1回の使用の中で2回たどる。Way を使った時は2回目はない（DomPlunder の PDF 8 ページ目）。印の持ち主の Estate は、受け継いだカードの指示をたどる（Dominion-Adventures-Rules の PDF 17 ページ目）。
   6. 解決し終えて、札がまだ場にあれば、解決後の窓（`ActionResolved`）を開く（Royal Carriage、Dominion-Adventures-Rules の PDF 14 ページ目、15 ページ目）。
   7. 同じ札を続けて使う指示（Throne Room）なら、1回目を完全に解決してから2回目に進む（Dominion2nd の PDF 14 ページ目）。テスト `throne_room_resolves_the_first_play_before_the_second`、`throne_room_on_throne_room_plays_two_actions_twice_each`。別の札が使う札（Vassal）は、アクションを使わない（同 8 ページ目、14 ページ目。テスト `vassal_turns_up_an_action_and_plays_it`）。
8. 札の移動が開く窓。手順の途中で起きる。
   1. 獲得は獲得の窓（`Gain`）を開く。Possession のターンでは、操られた人の獲得は操る人の獲得になり、効果が指す行き先でなくその札のふだんの獲得先（受け入れるカードではどれも捨て札）に行き、窓は操る人のものになる。獲得を頼んだ効果には、操られた人が何も得なかったと返す（Dominion-Alchemy-Rules の PDF 5 ページ目、wiki のページ）。テスト `a_gain_redirected_to_the_possessor_tells_the_effect_its_player_gained_nothing`。
   2. 廃棄は廃棄の窓（`Trash`）を開く。Tomb はここで働く（Dominion-Empires-Rules の PDF 14 ページ目）。何枚かを一度に廃棄する時は、全部を先に動かし、その後で札ごとに1つの廃棄の窓を開く（Dominion-Rules-DarkAges の PDF 3 ページ目、6 ページ目）。札をまたいで解決の順を選べることは後の作業で、M1 では結果が変わらない。Possession のターンの持ち主の廃棄は、脇に置く（Dominion-Alchemy-Rules の PDF 5 ページ目）。エンジンは廃棄の移動の中で脇に置き、その後で廃棄の窓を開く。wiki のページでは、札はいったん廃棄置き場に入り、脇に置くことは他の廃棄の効果と並ぶ効果である。受け入れるカードには廃棄置き場の札を動かすものがないので、結果は変わらない。
   3. 捨ては捨ての窓（`Discard`）を開く。何枚かを一度に捨てる時は、枚数を公開し、捨てた札の中から `Chance` が選んだ1枚を一番上として公開する。仮定（Q-0009）。ルールブックは一番上だけ見せればよいとし（Dominion2nd の PDF 7 ページ目）、どれを上にするかはプレイヤーに任せている。
   4. 捨て札を探して札を取った後は、どの札が動いたかによらず、残りから `Chance` で一番上を決めて公開する。仮定（Q-0004）。捨て札の順番は保たなくてよい（Dominion2nd の PDF 9 ページ目）。
9. Night フェイズ。Buy フェイズの後、手札の Night の札を何枚でも使える（Dominion-Nocturne-Rules の PDF 3 ページ目）。王国に Night の種類がない時、エンジンは Night フェイズの決定を置かない。使う時は手順 7。Werewolf は Night に使うと Hex を1枚だけめくり、他の各プレイヤーがそれに従う（同 3 ページ目、8 ページ目）。
10. Clean-up。
    1. Clean-up の始めの窓（`CleanupStart`）を開く。M1 でこの窓を使うカードはない（Dominion2nd の PDF 5 ページ目の Clean-up の始まり）。
    2. 場に残る札を決める。保留効果のホストと、ホストを直接使った札（ホストの `keeps`）は残る。ホストを使った札を使った札は残らない（Dominion-Adventures-Rules の PDF 5 ページ目、Seaside2nd の PDF 3 ページ目、ユーザーが提供した 2019 年の規則の変更を集めたページの、場に出さずに使った持続カードの節。[cards/seaside.md](cards/seaside.md) の共通の決まり）。Duration かどうかは、印の持ち主の Estate なら受け継いだカードで判断する（Dominion-Adventures-Rules の PDF 17 ページ目）。テスト `caravan_stays_in_play_until_the_clean_up_of_the_turn_it_draws_in`、`throne_room_on_caravan_stays_with_it_and_draws_two_next_turn`、`of_two_throne_rooms_only_the_one_that_played_the_caravan_stays`、`throne_room_on_throne_room_on_two_caravans_keeps_the_inner_one_with_both`、`throne_room_on_throne_room_on_village_and_smithy_keeps_nothing`、`throne_room_on_throne_room_on_outpost_keeps_the_inner_one_only`、`outpost_stays_in_play_until_the_clean_up_of_the_extra_turn`。
    3. 手札と、残らない場の札を、一度に捨て札に置く（Dominion2nd の PDF 5 ページ目）。そのターンに呼んだ Reserve の札は場の札なので、ここで捨てる。酒場マットの札は場にないので、捨てずにマットに残る（Dominion-Adventures-Rules の PDF 5 ページ目。テスト `ratcatcher_is_called_at_its_owner_s_next_turn_and_trashes_a_card_from_hand`、`ratcatcher_draws_a_card_gives_an_action_and_goes_to_its_owner_s_mat`）。一番上は、捨てた札の中から `Chance` が選ぶ。プレイヤーは選ばない。仮定（Q-0004）。ルールブックは順番を問わず、手札を場の札の下に隠してもよいとしている。Reckless の札は捨て札でなく山に戻る（DomPlunder の PDF 8 ページ目）。Clean-up まで手元に置いた Boon は Boon の捨て札に戻る（Dominion-Nocturne-Rules の PDF 3 ページ目）。
    4. 手札を引く。普通は5枚、そのターンに Outpost を使っていれば、追加ターンが来るかどうかによらず3枚（Dominion2nd の PDF 5 ページ目、2023 年のエラッタのページ）。山札が足りなければ D1。テスト `cleanup_discards_hand_and_play_and_draws_five`、`outpost_gives_an_extra_turn_with_a_hand_of_three`、`the_three_card_draw_shuffles_a_short_deck`。
    5. ターンの終わりの窓（`TurnEnd`）を、引いた後に開く。The River's Gift の1枚はここで引く（Dominion-Nocturne-Rules の PDF 11 ページ目）。
    6. このターンの間だけの保留効果（Merchant、The River's Gift）が消える。
11. ターンの後。
    1. Possession のターンなら、脇に置いた持ち主の廃棄の札を、その持ち主の捨て札に置く（Dominion-Alchemy-Rules の PDF 5 ページ目）。獲得でも捨てる動作でもないので、捨てる時の窓は開かない（wiki のページ）。wiki のページは、これがターンの終わりの他の効果と同時に起き、操る人が順を選ぶとする。受け入れるカードにはターンの終わりに働く効果がないので、窓の後に行う。戻す順は種類の番号の順で、最後の札が捨て札の一番上になる。仮定（Q-0015）。テスト `trashed_cards_are_set_aside_and_return_after_the_clean_up`。
    2. このターンに得た追加ターンを、Outpost のターン、Possession のターンの順で、列の最後に入れる。同じターンに両方を得たら Outpost のターンが先である（Dominion-Alchemy-Rules の PDF 5 ページ目）。Possession のターンは、そのターンに何回 Possession を使っても1つである（2023 年のエラッタ、wiki のページ。ルールブックの PDF 6 ページ目の、使った回数だけ増える決まりは古い）。取る順は手順 1.2。Outpost のターンも、そのターンに何回 Outpost を使っても1つである（2回目以降のものは必ず3回続けてのターンになる）。Outpost を使えば追加ターンを予約し、行えるかは取る時に手順 1.2 の制限で決まる（2023 年のエラッタ。Seaside2nd の PDF 5 ページ目の、使った時に前のターンで決める決まりは古い）。続けてのターンを数える時、Possession のターンは操られた人のターンに数える（Dominion-Alchemy-Rules の PDF 5 ページ目）。テスト `possession_and_outpost_in_one_turn_take_the_outpost_turn_first`、`two_possessions_in_one_turn_give_one_possessed_turn`、`throne_room_on_possession_gives_one_possessed_turn`、`an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s`、`outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own`、`outpost_in_the_turn_after_a_possessed_turn_gives_no_turn_but_a_hand_of_three`、`possession_in_a_possessed_turn_possesses_the_possessor`、`a_second_outpost_play_in_one_turn_does_nothing_more`、`outpost_in_the_turn_after_its_player_s_own_turn_gives_no_turn_but_a_hand_of_three`。
    3. Province の山が空か、Supply の山が3つ以上空なら、ゲームが終わる（Dominion2nd の PDF 4 ページ目、6 ページ目）。山が空になった時点ではなく、そのターンの終わりに判定する。終わるターンでも、Clean-up で次の手札を引き、ターンの終わりの窓を開いた後で判定する（テスト `the_turn_that_ends_the_game_draws_its_next_hand_and_runs_the_end_of_turn_window_first`）。基本カードの山も数える。得点は、手札、山札、捨て札、場、酒場マット、脇を含む、そのプレイヤーの全部の札と勝利点トークンで数える。酒場マットの札も1枚ずつ、ほかの札と同じく1回だけ数える（Dominion-Adventures-Rules の PDF 5 ページ目。テスト `a_ratcatcher_on_the_mat_counts_among_its_owner_s_cards_at_the_end`、`a_ratcatcher_on_the_mat_is_counted_once_at_the_end`）。同点なら、ターンの少ない方が勝つ。追加ターンは数えない（Dominion2nd の PDF 6 ページ目、Dominion-Alchemy-Rules の PDF 6 ページ目）。ターンも同じなら、勝ちを分け合う（`GameResult::winner` が `None`）。ゲームが終わったら、列に残る追加ターンも行わない（Dominion-Alchemy-Rules の PDF 6 ページ目）。テスト `the_game_ends_after_the_turn_that_empties_the_provinces`、`three_empty_supply_piles_end_the_game_and_two_do_not`、`scoring_and_the_tie_rule`、`the_extra_turn_does_not_count_for_the_tie_breaker`、`the_possessed_turn_does_not_count_for_the_tie_breaker`、`no_extra_turn_follows_the_turn_that_ends_the_game`、`the_game_ends_inside_the_extra_turn`、`the_game_ends_inside_a_possessed_turn`、`no_possessed_turn_follows_the_turn_that_ends_the_game`。
    4. 手順 1 に戻る。
