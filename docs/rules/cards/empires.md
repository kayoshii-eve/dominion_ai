# Empires のカード（M1、別の札を使う群）

Overlord と Debt の今の規則を、私たちの言葉で短く書く。カードの文面は写さない。手元の Empires のルールブック（以下 EM）は、Overlord が選んだ札に「なる」旧い規則と、Buy フェイズにだけ Debt を返す旧い規則を書く。どちらもエラッタで変わったので、ユーザーが 2026-12-17 に提供した日本語のドミニオン wiki のページが今の規則である（[ADR 0006](../../adr/0006-current-edition-only.md)）。ページはリポジトリに入れない。

出典の記号は [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号)にある。モデルと性質は [play-in-place.md](../../design/play-in-place.md)。エンジンは単位 4（ブランチ `m1/overlord-debt`）で Overlord と Debt を動かした。設計は [engine-architecture.md](../../design/engine-architecture.md) の「Overlord と Debt の単位」にある。

## Overlord

- コストは 8 Debt、種別は Action と Command（OL表、E19表）。
- 使うと、Supply の山の一番上の札から、Action で、Command でも Duration でもなく、コストが 5 コイン以下の札を1枚選び、その札を山に置いたまま使う（OL表、E25表、E19表）。
- コストに Potion か Debt がある札は「5 コイン以下」に入らない。比べる相手は「5 コイン、Potion なし、Debt なし」以下である（OL詳細）。
- 選べる札の範囲と、置いたまま使うことの意味は、Band of Misfits と同じである（OL詳細）。[dark_ages.md](dark_ages.md) の Band of Misfits の項のうち、コストの比べ方を除く全部がそのまま当てはまる。違いは、Band of Misfits が「この札より小さい」で比べ、Overlord が「5 コイン以下」で比べることだけである。そのため Overlord は 5 コインの札（Royal Carriage など）を選べ、コストを下げる効果は Overlord の選べる範囲を広げるだけである（OL表、BM表、OL詳細）。
- EM p.10 の旧い規則（選んだ札に場を離れるまでなる。自分を動かす指示は Overlord を動かす。Throne Room で何回か使っても1回目に選んだ札のまま）は、2019 年のエラッタの前のものである（E19表、OL表の下のエラッタの注）。今は、選んだ札は Supply に残り、自分を動かす指示は失敗し、Overlord は動かない。Encampment に当たる札を選んでも Overlord は山に戻らない（OLコメント）。
- Throne Room などで何回か使う時は、使うたびに選び直す（OL詳細が BM詳細 を指す）。
- 場を離れる時は Band of Misfits と同じで、選んだ札が場を離れたはずの Clean-up まで残る（OL詳細が BM離れ を指す）。入れ子になった時に外側の Overlord が残るかは、E19持続 の最後の段落（Throne Room の類が Command を使い、その Command が Duration を場に出さずに使う時、Duration を直接使っていない札は使ったターンの Clean-up で捨てる）で決まる。今の規則でもこの形は起きる。Overlord が Supply の Throne Room を選び、その Throne Room が手札の Overlord を使い、手札の Overlord がもう一度 Supply の Throne Room を選び、その Throne Room が手札の Duration を使う。手札の Overlord は Duration を直接使った Throne Room の代わりに残り、外側の Overlord は、選んだ Throne Room が Duration を直接使っていないので、このターンの Clean-up で捨てる（E19持続、BM離れ、DA p.5）。モデルの `Commands` の実行はこの形に届き、性質 P4 がこの答えと手順の結果を比べる（[play-in-place.md](../../design/play-in-place.md)）。

## Debt

- Debt はトークンで、持っている間はカードも Event も買えない。ほかには何もしない（ゲームの終わりにも何もしない）（EM p.4）。
- コストに Debt のある札か Event を買うと、その数の Debt を受け取る（EM p.4）。理由なく Debt を受け取ることはできず、Debt で過払いはできない（EM p.4）。
- 1 コインを払うと Debt を1つ返せる。返すことは Buy を使わない（EM p.4）。
- 返せる時: 2024 年の規則の変更で、自分のターンの中ならいつでも返せる（E24負債）。EM p.4 の「Buy フェイズに、財宝を出した後で」は旧い規則である。自分のターンでない時に返す機会を与えていた Capital の文は 2025 年 2 月に外れた（E25負債）。「いつでも」はカードの指示を解決している途中も含む（Q-0021、ユーザーの答え B）。エンジンは、手番のプレイヤーが答える全部の決定（フェイズの決定、窓、カードの決定）で、Debt とコインが 1 以上なら返す手を出す。相手のプレイヤーの決定（Attack への応答、Moat）では出さない。
- コインと Debt の比べ方: 両方の額が大きいか、一方が大きく他方が等しい時だけ大きい。Debt を書かない額は Debt 0、コインを書かない額はコイン 0 である。コインの計算（Bridge など）は Debt に効かない（EM p.4）。Potion も同じく、比べる側に Potion がある時だけ「以下」に入る（Dominion-Alchemy-Rules p.2、[alchemy.md](alchemy.md)）。
- Possession のターン: 操られた人が受け取るはずのトークンのうち、Debt だけは操る人が受け取る。勝利点トークンなどは操られた人のまま（POトークン、EM p.4、[alchemy.md](alchemy.md) の Possession の項目 10）。操られた人が前から持つ Debt は、そのターンの購入を止める（PO詳細の後の「対策法」の節、93 行目からの読み）。操られた人が前から持つ Debt は、そのターンに返せる（ターンは操られた人のもので、決めるのは操る人）。そのターンに操る人が受け取った Debt は、操る人のターンでないので、そのターンには返せない（PO詳細、POトークン、E24負債 からの読み。直接書いた出典はない）。そのターンに買った札の Debt は操る人が受け取るので、操られた人は（前から Debt を持たなければ）Debt を持たないままで、そのターンにもう一度買える（読み。購入を止めるのは操られた人の Debt で、直接書いた出典はない）。

Q-0007（Overlord の今の文面）と Q-0008（「より安い」と Debt の比べ方）は、上の OL表、OL詳細、BM詳細、EM p.4 で答えが出たので、[open-questions.md](../open-questions.md) で閉じた。

## エンジンのテスト

どれも `engine/src/cards/empires/overlord.rs` にある。

| 規則 | テスト |
|---|---|
| 選べる山（5 コインの Action は選べる、Duration、Command、Potion のコスト、空の山、Overlord 自身は選べない。Stop はない） | `the_choice_offers_the_piles_the_rule_allows_and_nothing_else` |
| Debt か Potion のあるコスト、Command と Duration の種別（受け入れる札にない形を作ったコストで） | `debt_and_potion_costs_are_never_cheap_enough` |
| 置いたまま使う。2つの使用を1回ずつ数える | `overlord_on_a_supply_village_plays_it_in_place` |
| 使い直すたびに選び直す（Throne Room、Royal Carriage） | `throne_room_on_overlord_asks_for_each_play`、`royal_carriage_on_overlord_asks_again` |
| 選んだ札の自分を動かす指示は失敗する（Supply の Royal Carriage は酒場マットへ行かない） | `the_inner_card_s_move_of_itself_fails` |
| Band of Misfits と同じ答えで同じ結果（play-in-place の P7） | `band_of_misfits_and_overlord_play_a_workshop_alike` |
| 選べる山がない時は何も尋ねず、Debt も返さない | `with_no_pile_allowed_overlord_asks_nothing_even_in_debt` |
| 選んだ山と Debt は公開、選んだ札が隠すものは隠れたまま | `the_pile_chosen_and_the_debt_are_shown_to_the_other_player`、`the_cards_a_supply_smithy_draws_are_hidden_from_the_other_player` |
| Debt のコストを買うと Debt を受け取り、コインは減らない | `buying_a_debt_cost_gives_its_tokens` |
| Debt があると何も買えない | `no_card_is_bought_while_in_debt` |
| Debt を持ったままターンを終えられる | `a_turn_ends_with_debt` |
| フェイズの決定で返す（Action、財宝、購入。Night の決定は受け入れる札では起きない） | `debt_is_paid_at_each_phase_decision` |
| カードの決定で返す | `debt_is_paid_at_a_card_s_decision` |
| 相手のターンには返せない | `the_other_player_does_not_pay_in_my_turn` |
| Possession のターン | `in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt`、`in_a_possessed_turn_the_possessed_player_buys_again_after_buying_debt`（読み） |
