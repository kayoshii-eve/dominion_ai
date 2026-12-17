# Empires のカード（M1、別の札を使う群）

Overlord と Debt の今の規則を、私たちの言葉で短く書く。カードの文面は写さない。手元の Empires のルールブック（以下 EM）は、Overlord が選んだ札に「なる」旧い規則と、Buy フェイズにだけ Debt を返す旧い規則を書く。どちらもエラッタで変わったので、ユーザーが 2026-12-17 に提供した日本語のドミニオン wiki のページが今の規則である（[ADR 0006](../../adr/0006-current-edition-only.md)）。ページはリポジトリに入れない。

出典の記号は [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号)にある。モデルと性質は [play-in-place.md](../../design/play-in-place.md)。エンジンはまだ動かさない（`Step::Become` と `BuyAnswer::PayDebt` は `todo!()`）。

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
- 返せる時: 2024 年の規則の変更で、自分のターンの中ならいつでも返せる（E24負債）。EM p.4 の「Buy フェイズに、財宝を出した後で」は旧い規則である。自分のターンでない時に返す機会を与えていた Capital の文は 2025 年 2 月に外れた（E25負債）。「いつでも」が、カードの指示を解決している途中まで含むかは決まらない。問い Q-0021。
- コインと Debt の比べ方: 両方の額が大きいか、一方が大きく他方が等しい時だけ大きい。Debt を書かない額は Debt 0、コインを書かない額はコイン 0 である。コインの計算（Bridge など）は Debt に効かない（EM p.4）。Potion も同じく、比べる側に Potion がある時だけ「以下」に入る（Dominion-Alchemy-Rules p.2、[alchemy.md](alchemy.md)）。
- Possession のターン: 操られた人が受け取るはずのトークンのうち、Debt だけは操る人が受け取る。勝利点トークンなどは操られた人のまま（POトークン、EM p.4、[alchemy.md](alchemy.md) の Possession の項目 10）。操られた人が前から持つ Debt は、そのターンの購入を止める（PO詳細の後の「対策法」の節、93 行目からの読み）。操られた人が前から持つ Debt は、そのターンに返せる（ターンは操られた人のもので、決めるのは操る人）。そのターンに操る人が受け取った Debt は、操る人のターンでないので、そのターンには返せない（PO詳細、POトークン、E24負債 からの読み。直接書いた出典はない）。

Q-0007（Overlord の今の文面）と Q-0008（「より安い」と Debt の比べ方）は、上の OL表、OL詳細、BM詳細、EM p.4 で答えが出たので、[open-questions.md](../open-questions.md) で閉じた。
