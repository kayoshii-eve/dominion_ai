# Alchemy の試金石のカード（M1）

エンジンが動かす Alchemy のカード2種の裁定を、カードごとに短く書く。出典は `sources/rulebooks/text/Dominion-Alchemy-Rules.txt` で、ページは PDF のページ順（文字起こしの改ページで数えた番号）である。カードの文面は写さず、私たちの言葉で書いた。ルールブックで決まらない読みは「仮定」と書き、[未決の質問](../open-questions.md) の ID を添える。

Possession は 2023 年のエラッタで効果が変わった。手元の Alchemy のルールブックは変わる前の版で、オンラインの対局は変わった後の規則で動く。リポジトリは現行版だけを実装する（[ADR 0006](../../adr/0006-current-edition-only.md)）。そのため Possession は、ユーザーが 2026-12-16 に貼った日本語のドミニオン wiki の Possession のページ（2026-11-14 の版。以下「wiki のページ」）に従う。このページはリポジトリに入れない（`sources/` の下、[ADR 0007](../../adr/0007-external-sources-stay-local.md)）。wiki のページとルールブックが食い違う所は、wiki のページが今の規則として優先する。

各カードのテストは、そのカードのファイル `engine/src/cards/alchemy/<名前>.rs` の `tests` にあり、コメントに確かめたページを書いた。ターンの手順は [turn-structure.md](../turn-structure.md) にある。

## 準備

- 王国カードのコストに Potion があれば、Potion の山を Supply に置く。プレイヤーの数によらず 16 枚である（PDF 2 ページ目）。王国にそうしたカードがなければ置かない。Potion の山が空になれば、終了の条件の空の山に数える（同 2 ページ目）。エンジンでは Potion の山を基本の山の後、王国の山の前の種類に置く。Potion を置かない王国では、種類の並びは前の単位と同じである。

## カード

- **Potion**（PDF 2 ページ目）: 基本の財宝で、コストは 4。使うとコインの代わりに Potion を1つ得る。コストに Potion のある札を買うには、そのコインと Potion が要る。使わなかった Potion はターンの終わりに消える。決定が要らず持ち主に害もないので、まとめて出すモードで出す（Q-0006 のユーザーの決定）。
- **Possession**: コストは 6 コインと Potion（PDF 2 ページ目）。使った人を「操る人」、追加のターンを行う人を「操られた人」と呼ぶ。2人戦では、操られた人は相手である。

### Possession の今の規則

各項目に、出典（wiki のページ、ルールブック、その両方）と、このブランチが 2023 年のエラッタの回の前にすでにそう動いていたかを書く。「変えた」は、エラッタの回でエンジンを直した項目である。

1. 使うと、このターンが完全に終わった後（Clean-up で捨てて次の手札を引いた後）に、操られた人が追加のターンを1回行う。出典は両方（PDF 5 ページ目）。前から動いていた。テスト `possession_gives_a_turn_after_this_one_that_the_possessor_decides`。
2. 1つのターンに何回使っても、得る追加のターンは1回である。2枚使っても、Throne Room で2回使っても同じ。出典は wiki のページ（2023 年のエラッタ）。ルールブックの PDF 6 ページ目は、使った回数だけ追加のターンが増えるとしていて、これは古い規則である。このブランチは回数を足していたので、変えた。テスト `two_possessions_in_one_turn_give_one_possessed_turn`、`throne_room_on_possession_gives_one_possessed_turn`。
3. その追加のターンが操られた人の2回続けての追加ターンになる時は、そのターンを行わない。「続けて」はターンが行われる順で数える。直前のターンが同じ人の追加ターン（Outpost のターンでも Possession のターンでも）なら行わず、直前が相手のターンなら行う（相手の Possession のターンの直後でもよい）。エンジンは、待っているターンを取る時に判定し、行わないターンは列から外す。出典は wiki のページで、ページの3人戦の例は、ある人の Possession のターンの直後に別の人の Possession のターンを行う。間に相手のターンがあれば続きが切れることは、ページが直接書かない読みである（Q-0017）。このブランチには制限がなかったので、変えた。テスト `a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken`、`a_possessed_turn_after_the_other_player_s_turn_is_taken_after_an_outpost_turn`、`possessed_turns_of_the_two_players_may_follow_each_other`、型のテスト `the_queue_takes_the_turn_the_page_s_rule_takes`（`engine/src/turn.rs`）。
4. 操る人はそのターンの間、操られた人が見てよい札を全部見る。Clean-up で引いた次の手札も見る。カードの効果で操られた人が見る札（Sentry で見る山札の上、Harbinger で調べる捨て札）も見る。前のターンまでに操られた人だけが見た札と、効果で調べない捨て札の中身は見ない。出典は両方（PDF 5 ページ目、3 ページ目の例）と、Q-0010 のユーザーの回答（選択肢 A、2026-12-16）。前から動いていた。テスト `the_possessor_sees_the_possessed_hand_and_holds_the_choices`、`the_possessor_sees_the_next_hand_drawn_in_the_clean_up`、`the_possessor_sees_the_discard_pile_harbinger_looks_through`。
5. 操る人が、操られた人の決定を全部行う。出典は両方（PDF 5 ページ目）。前から動いていた。テスト `a_caller_asks_the_possessor_and_its_observation_holds_what_it_may_know`。
6. そのターンは操られた人のターンで、カードの「あなた」は操られた人を指す。操られた人の Caravan の次のターンの効果はそのターンの始めに働き、Outpost の条件の「前のターン」でもそのターンは操られた人のものに数える。出典は両方（PDF 5 ページ目）。前から動いていた。テスト `caravan_in_a_possessed_turn_draws_for_the_possessed_player_next_turn`、`outpost_in_the_turn_after_a_possessed_turn_does_nothing`。
7. 操られた人が得るはずの札は、操る人が得る。置く場所は、効果が指す場所（手札、山札の上）ではなく、その札のふだんの獲得先である。エンジンが受け入れるカードはどれも、ふだんは捨て札に得るので、操る人の捨て札に行く。獲得の窓は操る人のものである。出典は両方（PDF 5 ページ目はどこへ行くはずでも捨て札、wiki のページはその札のふだんの獲得先で、手札や山札の上に得る札の例を挙げる）。受け入れるカードの範囲では、前から動いていた。基本セットで獲得するカードはどれも確かめた。テスト `a_card_bought_in_the_possessed_turn_goes_to_the_possessor`（買う）、`mine_in_a_possessed_turn_sets_aside_the_treasure_and_the_possessor_gains_the_new_one`、`artisan_in_a_possessed_turn_gains_for_the_possessor_and_puts_back_one_of_p1_s_cards`、`bureaucrat_in_a_possessed_turn_gains_for_the_possessor_and_hits_it`、`bandit_in_a_possessed_turn_gives_the_possessor_the_gold_and_trashes_its_treasure`、`workshop_in_a_possessed_turn_gains_for_the_possessor`、`remodel_in_a_possessed_turn`、`witch_in_a_possessed_turn_curses_the_possessor`（Curse を得るのは相手である操る人で、自分の獲得として得る）。
8. 獲得した札を後で読む効果には、操られた人は何も得なかったことになる。出典は wiki のページ。基本セットにも試金石の4種にも、獲得した札を読むカードはない。エンジンの獲得の手順は、操る人に回した獲得を、頼んだ効果に「何も動かなかった」として返すように変えた。テスト `a_gain_redirected_to_the_possessor_tells_the_effect_its_player_gained_nothing`。
9. 購入した時に働く効果は操られた人に、獲得した時に働く効果は操る人に働く。出典は wiki のページ。受け入れるカードにはどちらもない。獲得の窓が操る人のものであることは 7 のとおり。
10. 操られた人がそのターンに得るトークンは、操られた人のものである。Debt だけは操る人が得る。出典は両方（PDF 5 ページ目も、Debt の他のトークンは操る人に行かないと書く）。このブランチは勝利点トークンを操る人に渡していたので、変えた。受け入れるカードにトークンを与えるものはないので、手順を直接動かすテストと、Possession のターンの中で手順を動かしてゲームの終わりまで進めるテストで確かめた。テスト `victory_tokens_of_a_possessed_turn_stay_with_the_possessed_player`、`victory_tokens_got_in_a_possessed_turn_count_for_the_possessed_player_at_the_end`。Debt を受け入れる単位は、購入のコストの Debt（`turn.rs` の `pay`）と Debt の返済を操る人に回す。コードにその印を書いた。
11. 操られた人の札が廃棄されると、廃棄として扱い（廃棄で働く効果は働く）、その後で脇に置き、そのターンの Clean-up の後で操られた人の捨て札に置く。戻すことは獲得ではなく、捨てる動作でもない（捨てる時に働くカードは働かない）。操られた人のものでない札は脇に置かない。出典は両方（PDF 5 ページ目、3 ページ目の例。順と、捨てる動作でないことは wiki のページ）。前から動いていた。エンジンは脇に置くことを廃棄の移動の中で行い、その後で廃棄の窓を開く。wiki のページでは、札がいったん廃棄置き場に入り、脇に置くことは操る人が他の廃棄の効果と順を選ぶ効果である。受け入れるカードには廃棄置き場から札を動かすものがないので、結果は同じになる（`zones.rs` の `trash_for` に、そうしたカードを受け入れる時の印を書いた）。脇の札を捨て札に戻す時は、捨てる時の窓を開かない。テスト `trashed_cards_are_set_aside_and_return_after_the_clean_up`、`sentry_in_a_possessed_turn_shows_the_possessor_the_cards_and_sets_the_trashed_one_aside`、`bandit_in_a_possessed_turn_gives_the_possessor_the_gold_and_trashes_its_treasure`（操る人の財宝は廃棄置き場に残る）。脇の札を戻す順は Q-0015 の仮定のまま。
12. 操られた人が使った Attack は操る人に当たり、操る人は自分の手札の Reaction で答える。出典は両方（PDF 5 ページ目）。前から動いていた。テスト `militia_in_a_possessed_turn_hits_the_possessor`、`the_possessor_answers_the_attack_with_its_own_moat`。
13. ゲームの終わりは各ターンの終わりに判定する。Possession を使ったターンでゲームが終われば、Possession のターンは行わない。Possession のターンの終わりで終われば、その後のターンも行わない。出典は両方（PDF 6 ページ目）。前から動いていた。テスト `no_possessed_turn_follows_the_turn_that_ends_the_game`、`the_game_ends_inside_a_possessed_turn`。
14. 追加のターンは、同点の時に比べるターンの数に入れない。出典は両方（PDF 6 ページ目、Seaside2nd の PDF 5 ページ目、wiki のページのコメント欄の回答）。前から動いていた。テスト `the_possessed_turn_does_not_count_for_the_tie_breaker`。
15. Possession は Duration ではなく、使ったターンの Clean-up で捨てる。Throne Room で使っても、Throne Room は場に残らない。Attack でもない。出典は両方（PDF 6 ページ目）。前から動いていた。テスト `possession_is_discarded_in_the_clean_up_of_its_own_turn`、`throne_room_on_possession_gives_one_possessed_turn`。
16. 操られたターンに Outpost を使うと、操られた人が自分の追加ターンを得て、そこでは自分で決める（前のターンが操る人のものなので、Outpost は働く）。操られたターンに Possession を使うと、操られた人が左隣（2人戦では操る人）を操る。出典は両方（PDF 5 ページ目、6 ページ目）。前から動いていた。テスト `outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own`、`possession_in_a_possessed_turn_possesses_the_possessor`。
17. 同じターンに Outpost と Possession を使うと、Outpost のターンが先である。別のターンに予約された追加ターンは、予約された順に行う（Q-0011 のユーザーの回答）。wiki のページの決まり（直前のターンのプレイヤーの追加ターンから、手番の順に行い、1人に複数あればその人が選ぶ）は、2人戦で Outpost と Possession だけなら、どの場面でも同じターンを選ぶ（型のテスト `the_queue_takes_the_turn_the_page_s_rule_takes`）。出典は両方（PDF 5 ページ目）。前から動いていた。テスト `possession_and_outpost_in_one_turn_take_the_outpost_turn_first`。
