# 外部の資料は git に入れず、カードの文面を写さない

状態: 一部を [ADR 0009](0009-rulebooks-as-main-rule-source.md) が置き換えた。ユーザーが Special:Export で Wiki を書き出す方法は、やめた。

外部から取り込んだ資料は、git に入れないローカルのフォルダ `sources/` に置く。Wiki の書き出し、ルールブックの PDF、ユーザーの対局ログがこれに当たる。リポジトリには、私たちの言葉で書き直した仕様と、出典の URL だけを入れる。カードの文面と画像は写さない。リポジトリは public で、文面と画像の権利は Rio Grande Games などにあるからだ。

Dominion Strategy Wiki は、bot 判定（Anubis）で自動取得を拒んでいる。判定を回避したり、ブラウザを自動操作して取得したりはしない。代わりに、ユーザーが自分のブラウザの Special:Export でページを書き出す。この手間が大きすぎる時は方法を見直す。見直すかどうかの判断は [issue #1](https://github.com/kayoshii-eve/dominion_ai/issues/1) で追う。この書き出しは、2026-12-16 にやめた（[ADR 0009](0009-rulebooks-as-main-rule-source.md)）。

対局ログをリポジトリに入れる時は、プレイヤー名を伏せる。
