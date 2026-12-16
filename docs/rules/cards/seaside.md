# Seaside の試金石のカード（M1）

エンジンが動かす Seaside 第2版のカード2種の裁定を、カードごとに短く書く。Outpost は 2023 年のエラッタに従う（下）。出典は `sources/rulebooks/text/Seaside2nd.txt` で、ページは PDF のページ順（文字起こしの改ページで数えた番号）である。カードの文面は写さず、私たちの言葉で書いた。ルールブックで決まらない読みは「仮定」と書き、[未決の質問](../open-questions.md) の ID を添える。

各カードのテストは、そのカードのファイル `engine/src/cards/seaside/<名前>.rs` の `tests` にあり、コメントに確かめたページを書いた。ターンの手順と窓は [turn-structure.md](../turn-structure.md) にある。

## 共通の決まり（Duration）

- Duration は、まだすることが残っている間、Clean-up で捨てない。最後に何かをしたターンの Clean-up まで場に残る（PDF 3 ページ目）。エンジンでは、後の効果か「場に残すだけの項目」を登録した札が、その項目が使い終わるまで保留効果のホストになり、Clean-up で残る。
- Throne Room が Duration を2回使うと、Throne Room もその Duration と同じだけ場に残る（PDF 3 ページ目）。エンジンでは、使われた札の `keeps` に Throne Room が入り、残る札が残す札も残る。Throne Room が Throne Room を使い、その Throne Room が Duration を使った時は、2枚の Throne Room がどちらも残る（推論。PDF 3 ページ目は Throne Room が直接使った場合を書く）。
- 次のターンの始めにする効果は必須で、持ち主のターンの始めの窓に出る。同じ効果を何回登録しても1つの項目にまとめ、1回ずつ解決する。

## カード

- **Caravan**（PDF 4 ページ目、3 ページ目）: 使うと1枚引き、+1 アクション。持ち主の次のターンの始めに1枚引く。次のターンは持ち主のターンなら種類を問わない（Outpost のターンでも、Possession で操られるターンでもよい）。その時に引く札は持ち主だけが知る（Possession のターンなら操る人も知る）。引く札がなくても場に残り、次のターンに何も引かずに、そのターンの Clean-up で捨てる。Throne Room で使うと、今2枚、次のターンに2枚引き、Throne Room も残る。
- **Outpost**: Outpost の効果は、2023 年 9 月のエラッタで変わった。Seaside2nd（2022 年の版）はその前の版で、オンラインの対局は変わった後の規則で動く。リポジトリは現行版だけを実装する（ADR 0006）ので、Outpost は、ユーザーが提供した日本語のドミニオン wiki の、追加ターンに関する 2023 年のエラッタのページ（2025-03-04 の版。以下「エラッタのページ」。リポジトリには入れない）に従う。
  - 使うと、このターンの Clean-up で3枚だけ引く。追加ターンが来るかどうかによらない。そして、このターンの後に追加ターンを1回予約する。そのターンが、そのプレイヤーの3回続けてのターンになる時は行わない（エラッタのページ）。続けてのターンは、ターンが行われる順で数え、Possession のターンは操られた人のターンに数える。判定は、待っている追加ターンを取る時に行う（[turn-structure.md](../turn-structure.md) の手順 1.2）。
  - 前の版との違い: Seaside2nd の PDF 5 ページ目は、そのターンに初めて使った Outpost で、前のターンが他のプレイヤーのものだった時だけ、3枚の手札と追加ターンを与えた。今は、条件が合わない時も手札は3枚になる。そのターンの2枚目の Outpost も3枚にするが、その追加ターンは必ず3回続けてのターンになるので、追加ターンは1回である（Throne Room で使っても同じ）。
  - 2人戦で Outpost と Possession だけなら、Outpost の追加ターンは、使ったターンの前のターンが他のプレイヤーのものだった時に限って、しかも使ったターンのすぐ次に行われる。それ以外の時は、取る時にすぐ外れる（型のテスト `an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s`、`engine/src/turn.rs`）。そのため、自分の追加ターン（Outpost のターン、Possession のターン）の直後の自分のターンで使った Outpost は、追加ターンを与えず、次の手札だけを3枚にする。操られたターンで使った Outpost は、前のターンが操る人のものなので追加ターンを与える（Dominion-Alchemy-Rules の PDF 5 ページ目とも合う）。Possession のページの脚注は、Outpost についても追加ターンが続く時は得られないとまとめているが、この最後の場合だけ答えが違い、エンジンはエラッタのページに従う。
  - 追加ターンは手札の枚数のほかは普通のターンで、同点の判定に数えない（PDF 5 ページ目）。ゲームが終わるターンに使っても、追加ターンは行わない（Dominion-Alchemy-Rules の PDF 6 ページ目）。
  - 場に残るか: 追加ターンが来る Outpost（そのターンの最初の Outpost で、前のターンが他のプレイヤーのもの）は、追加ターンが始まるまで場に残す項目を持ち、追加ターンの Clean-up で捨てる（PDF 3 ページ目の Duration の決まりからの読み、Q-0016）。追加ターンが来ない Outpost（そのターンの2枚目、続けてのターンの中で使ったもの）は、後のターンにすることがないので、そのターンの Clean-up で捨てる（同じ読み）。Throne Room で使うと、Throne Room も追加ターンの Clean-up まで残る。
  - テスト（`engine/src/cards/seaside/outpost.rs`、`engine/src/cards/alchemy/possession.rs`）: `outpost_gives_an_extra_turn_with_a_hand_of_three`、`outpost_in_the_turn_after_its_player_s_own_turn_gives_no_turn_but_a_hand_of_three`、`of_two_outposts_in_one_turn_only_the_first_stays`、`a_second_outpost_play_in_one_turn_does_nothing_more`（Throne Room）、`outpost_in_the_turn_after_a_possessed_turn_gives_no_turn_but_a_hand_of_three`、`outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own`、`an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`。
