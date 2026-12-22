# ルール文書

`docs/rules/` には、Dominion のルールを私たちの言葉で書き直した文書を置く。日本語で書き、根拠にした出典の URL を各文書に付ける。カードの文面は写さない（[ADR 0007](../adr/0007-external-sources-stay-local.md)）。

カードごとの機械可読な仕様は `data/cards/` にある。ここには、ターンの流れ、山札の扱い、王国の決め方など、カードをまたぐ決まりと、採った解釈の記録を置く。

## 出典の優先順位

1. Dominion Strategy Wiki のカードのページと裁定、公式ルールブック、作者 Donald X. が公開した裁定を使う。
2. それで決まらない時や、出典同士が食い違う時は、[open-questions.md](open-questions.md) に書いてユーザーに聞く。

実際の主な出典は公式ルールブックで、Wiki は質問に答える時にユーザーが1ページずつ読んでもよい（[ADR 0009](../adr/0009-rulebooks-as-main-rule-source.md)）。

dominion.games の挙動は、ルールの拠り所にしない（[ADR 0005](../adr/0005-rules-authority.md)）。

## 拡張ごとの、拠り所のルールブック

`sources/rulebooks/` には各拡張の最新の版がある。下の表の版の後の変更は、各文書が挙げる wiki のページに従う。

| 文書 | ページ番号を引く版 | 読み比べた新しい版 | 新しい版との規則の違い |
|---|---|---|---|
| [dominion.md](cards/dominion.md) | Dominion 第2版（`Dominion2nd`） | 2021 | ない |
| [seaside.md](cards/seaside.md) | Seaside 第2版（2022）。Treasury は 2026 | 2026 | Outpost、Treasury |
| [alchemy.md](cards/alchemy.md) | 2018 | 2021 | ない |
| [adventures.md](cards/adventures.md) | 2015。Giant の一部は 2022 | 2022 | -1 Card のトークン、エラッタで変わった札（文書の冒頭） |
| [empires.md](cards/empires.md) | 2016。コインと上限の一部は 2021 | 2021 | Overlord、Donate、Mountain Pass、Villa |
| [menagerie.md](cards/menagerie.md) | 2020。Way of the Mouse の準備は 2025 | 2025 | 場を離れた Duration、Cavalry、Way of the Mouse の脇の札 |
| [nocturne.md](cards/nocturne.md) | 2017。Necromancer は 2021 も | 2021 | Necromancer の順 |
| [dark_ages.md](cards/dark_ages.md) | 2020（手元の最新の版） | | |
| [plunder.md](cards/plunder.md) | 2022（手元の最新の版） | | |

## 未決の質問の流れ

質問は [open-questions.md](open-questions.md) に1問ずつ書く。状態は次の順に進む。

1. `未回答`: 質問を書いた。分かっている事実と出典、選択肢があれば選択肢を添える。統括がある程度ためてから、ユーザーにまとめて出す。
2. `回答済み`: ユーザーが答えた。回答欄に答えと日付を書く。
3. `反映済み`: 答えをこの `docs/rules/` の文書か `data/cards/` に反映した。反映先へのリンクを回答欄に足す。

答えを待つ間は、その質問に依存しない作業を進める。依存する箇所は、信じる読みを仮定として明記したうえで実装する。仮定を置いたコードやデータには、質問の ID（`Q-0001` など）を書き添える。
