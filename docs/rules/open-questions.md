# 未決の質問

公開された裁定で決まらないルールと、範囲の判断をここにためる。統括がまとめてユーザーに出す。流れは [README.md](README.md) にある。

## 書式

各質問は次の項目を持つ。

- ID: `Q-0001` のように、連番で振る。欠番にしても詰め直さない。
- 質問した日: `YYYY-MM-DD`。
- 状態: `未回答`、`回答済み`、`反映済み` のどれか。
- 質問: 何を決めたいのか。
- 分かっていること: 事実と出典の URL。確認できたものと、確認できていないものを分けて書く。
- 選択肢: 自然な選択肢がある時だけ書く。
- 回答: 答えと日付。未回答の間は空にする。

出典のラベルは [docs/research/data-and-formats.md](../research/data-and-formats.md) に合わせる。`[確認]` は実物を読んで確かめたもの、`[二次]` は二次情報、`[未確認]` は確かめていないものを指す。

## Q-0001 dominion.games のレート戦の王国の決め方

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: dominion.games の2人戦のレート戦は、王国をどう作るのか。次の点を知りたい。
  - ランドスケープ（Events、Landmarks、Projects、Ways、Traits、Allies、Prophecies）を何枚入れるか。枚数と、選び方（王国カードと同じ山から選ぶのか、別に選ぶのか）。
  - Colony / Platinum と Shelters を使うかどうかの決め方と、その確率。
  - Young Witch の bane をどう選ぶか。
  - 除外されるカードやランドスケープ、選ばれやすさに重みがあるかどうか。
- 分かっていること（出典は [docs/research/data-and-formats.md](../research/data-and-formats.md) の2節）。どれも Shuffle iT フォーラムの投稿で、古いものは 2017〜2019 年頃のため、現行仕様の保証はない。
  - 卓の主催者が、王国の抽出元のカード集合と Advanced Options を指定する。Find a game は familiar cards を無視する。[確認: https://forum.shuffleit.nl/index.php?topic=845.0]
  - Colony / Platinum と Shelters は、管理者 Stef の返信によると、王国を作った後でカードを1枚ランダムにめくり、Prosperity なら Colony、Dark Ages なら Shelters を使う推奨ルール（flip）に従う。オンラインではこのルールを無視して手動で指定することもできる。レート戦で同じかどうかは記載がなく、確率の数値は未確認。[確認: https://forum.shuffleit.nl/index.php?topic=4051.0]
  - レート戦の王国の決め方、ランドスケープの枚数、Young Witch の bane の規則を定めた公式文書は見つかっていない。マッチメイキングのページ（topic=845）にランドスケープの語はない。[未確認]
  - 5人以上、bot 入り、familiar cards を尊重する卓は、常に unrated になる。[確認: https://forum.shuffleit.nl/index.php?topic=1679.0]
- 選択肢: なし。事実が分かれば決まる。ユーザーの経験で分かる範囲を教えてほしい。
- 回答:

## Q-0002 プロモカードを対象にするか

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: プロモカードをエンジンの対象に入れるか。ADR 0001 は全拡張を対象としているが、プロモカードの扱いは決めていない。
- 分かっていること:
  - 無料アカウントは 2nd edition の基本セットだけ。[二次]
  - dominion.games は、購読しているカードを卓の参加者のいずれかが持っていれば使える。[確認: https://forum.shuffleit.nl/index.php?topic=2246.0]
  - dominion.games がどのプロモカードを提供しているかは、確かめていない。[未確認]
  - dominiontabs の card_db には、set タグが promo のエントリが 14 件ある（ランドスケープ型 1、それ以外 13）。fan set や版違いを含むため、実際のプロモカードの枚数とは一致しない。名前、コスト、種別の事実は取れる。[確認: https://raw.githubusercontent.com/sumpfork/dominiontabs/master/card_db_src/cards_db.json を集計した結果、docs/research/data-and-formats.md の1.2節]
- 選択肢:
  - A. すべてのプロモカードを入れる。
  - B. dominion.games が提供するプロモカードだけを入れる。
  - C. プロモカードは入れない。
- 回答:
