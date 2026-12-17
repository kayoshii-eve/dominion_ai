# Menagerie のカード（M1、別の札を使う群）

Way of the Mouse と、Way の一般の規則のうちこの群に効くものを、私たちの言葉で短く書く。カードの文面は写さない。手元の Menagerie のルールブック（2020 年の版、以下 ME）は 2025 年 2 月のエラッタの前の版である。Way of the Mouse の wiki のページは手元にない。2025 年 2 月のエラッタのページ（E25表）が、今の準備の条件を与える。

出典の記号は [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号)にある。モデルと性質は [play-in-place.md](../../design/play-in-place.md)。エンジンは Way の選択（`ChooseWay::resume`）と `Step::PlayAside` をまだ動かさない（`todo!()`）。

## Way の一般の規則（この群に効くもの）

- Way は Action の札に、もう1つの使い方を与える。札の指示に従うか、Way の指示に従うかを選ぶ。Way を選ぶと、その使用では札の指示を何もしない（ME p.3）。
- 区切り線の下の文は Way を使っても変わらない（ME p.3）。
- Way の指示の「この札」は、Way に使った札を指す（ME p.3）。
- 何回か使われる札は、使用ごとに Way を使うかを選ぶ。Duration は、少なくとも1回は自分の指示で使われた時だけ場に残る（ME p.3）。
- 「最初に」働く能力（Moat や Kiln）の後で Way を選ぶ（ME p.3）。
- Adventures のトークンは、Way を使った使用にも働く（ME p.3）。
- Way of the Chameleon 以外の Way は、札の指示を置き換えるもので、札の指示に従ったことにはならない（R23詳細）。

## Way of the Mouse

- 準備: この対局の王国にない、コストが 2 コインか 3 コインの王国の Action の札を1枚、脇に置く。その札の準備も行う（ME p.14）。2025 年 2 月のエラッタで、Duration は脇に置けなくなった（E25表）。
- Way として使うと、脇の札を、脇に置いたまま使う（ME p.14、E25表）。
- 脇の札は場にないので、自分を動かす指示は失敗する（ME p.14 の Embargo の例）。区切り線の下の文（準備を除く）は何もしない（ME p.14）。
- Way に使った札（手札から使った札）は場に出ている。その使用は、その札の使用として数える。脇の札の使用も1回の使用である（ME p.3 と ME p.14 からの読み。直接書いた出典はない）。
- 脇の札が Command であることはない。ME p.14 の条件（2 か 3 コイン）に当てはまる Command の王国の札は、手元のページの Command の一覧にない（`band_of_misfits.txt` の 174 行目と `overlord.txt` の 91 行目の一覧）。

## 決まらないこと

- 脇の札を Way of the Mouse が使った時、その使用にもう一度 Way of the Mouse を使えるか。使えるなら、プレイヤーは同じ脇の札を何回でも続けて使え、使用の入れ子が止まらない。手元の出典に書いた所はない。問い Q-0019。モデルは当面、その使用には Way を出さないとする（`PlayInPlace.tla` の `WayLegal`）。
- Band of Misfits や Overlord が Supply から使った札、Estate が使った脇の札の使用に Way を使えるか。BM利用 は、Band of Misfits が使った札に Way of the Horse を使う使い方を挙げ、Band of Misfits 自身に使わないよう注意している（使い方の節で、規則の節ではない）。モデルは当面、使えるとする（同じ `WayLegal`）。問い Q-0019 に含めた。
