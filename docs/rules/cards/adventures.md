# Adventures のカード（M1、別の札を使う群）

Inheritance と Royal Carriage の今の規則を、私たちの言葉で短く書く。カードの文面は写さない。手元の Adventures のルールブック（2015 年の版、以下 AD）の Inheritance は、2019 年、2022 年、2025 年 2 月のエラッタの前の規則で、Estate が受け継いだ札の能力と種別を得る。今は、Estate が受け継いだ札を脇に置いたまま使う。ユーザーが 2026-12-17 に提供した日本語のドミニオン wiki のページが今の規則である（[ADR 0006](../../adr/0006-current-edition-only.md)）。ページはリポジトリに入れない。

出典の記号は [play-in-place.md の「出典の記号」](../../design/play-in-place.md#出典の記号)にある。モデルと性質は [play-in-place.md](../../design/play-in-place.md)。エンジンは Inheritance の購入（`BuyAnswer::Event`）、酒場マットの札を呼ぶこと（`Step::Call`）、使い直し（`Step::Replay`）をまだ動かさない（どれも `todo!()`）。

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
- Possession のターン: 呼ぶのは操られた人の酒場マットの Royal Carriage で、呼ぶかは操る人が決める（PO詳細 と RC詳細 からの読み。直接書いた出典はない）。
