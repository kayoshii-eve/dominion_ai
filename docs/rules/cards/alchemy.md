# Alchemy の全カード（王国カード 12 種と Potion）

Alchemy の王国カード 12 種と基本の財宝 Potion の裁定を、カードごとに短く書く。エンジンが動かすのはこのうち Potion、Possession、Familiar、University、Apprentice、Transmute、Philosopher's Stone、Vineyard の8種で、ほかの5種の項は実装の拠り所になる。

出典は `sources/rulebooks/text/Dominion-Alchemy-Rules.txt` と同じ PDF（以下「ルールブック」。2018 年の版）で、ページは PDF のページ順（文字起こしの改ページで数えた番号）である。ルールブックの後の変更は、次の日本語のドミニオン wiki のページに従う。ルールブックとページが食い違う所では、後の裁定であるページを採る。どのページもリポジトリには入れない（`sources/` の下、[ADR 0007](../../adr/0007-external-sources-stay-local.md)）。

- 2022 年のエラッタをまとめたページ（2026-05-06 の版）: Alchemist、Herbalist
- 錬金術師（2026-12-20 の版）、薬草商（2026-11-14 の版）、ゴーレム（2026-12-02 の版）、念視の泉（2026-11-14 の版）、使い魔（2026-11-14 の版）、賢者の石（2026-09-20 の版）の各カードのページ
- 特性「無謀な」のページ（2026-10-03 の版）: Reckless との関係
- 2026 年 4 月のエラッタのページ（2026-05-06 の版）: Alchemy のカードは変わらない
- Possession のページは、下の「Possession」の項に書く

Apothecary、Apprentice、Transmute、University、Vineyard、Potion は、カードのページが手元になく、ルールブックに従う。カードの文面は写さず、私たちの言葉で書いた。ルールブックで決まらない読みは「仮定」か「読み」と書き、[未決の質問](../open-questions.md) にしたものは ID を添える。

コストと種別は `data/cards/alchemy/` に従う。引く枚数などの数は、PDF の 4 ページ目から 6 ページ目の画像で読んだ。動かすカードのテストは、そのカードのファイル `engine/src/cards/alchemy/<名前>.rs` の `tests` にあり、コメントに確かめたページを書いた。ターンの手順と窓は [turn-structure.md](../turn-structure.md) にある。

本文の「+P」は、コストに Potion が1つあることを表す。

## 共通の決まり

### Potion の山

- 王国カードのコストに Potion があれば、Potion の山を Supply に置く。プレイヤーの数によらず 16 枚である（PDF 2 ページ目）。王国にそうしたカードがなければ置かない。Potion の山が空になれば、終了の条件の空の山に数える（同 2 ページ目）。エンジンでは Potion の山を基本の山の後、王国の山の前の種類に置く。Potion を置かない王国では、Potion の山の種類は並びに入らない。
- プロモの Black Market を使う時は、その山札に +P の札があっても Potion の山を置く（PDF 2 ページ目）。
- Potion は基本の札で、王国の山ではない。Trait は付かない。
- Way of the Mouse の脇の札はコインが 2 か 3 の札に限るので、+P の札は選ばれない（[menagerie.md](menagerie.md)）。

### 支払い

- +P の札を買うには、表示のコインと、使っていない Potion が1つ要る。同じターンに2枚買うには Potion が2つと購入権が2つ要る（PDF 2 ページ目）。
- 使わなかった Potion は、コインと同じくターンの終わりに消える。Potion の札そのものは残る（同 2 ページ目）。

### +P を含むコストの比べ方

コストは、コインと Potion を別々の部分として比べる（PDF 2 ページ目から 3 ページ目、Q-0008）。

| 効果の言い方 | Potion の扱い | 例 |
|---|---|---|
| ある額以下 | 基準の額に Potion がある時だけ、+P の札が入る。Potion のない札も入る | University は +P の札を獲得できない。Golem（4+P）を Remodel で廃棄すると、6+P 以下なので Possession も Golem も獲得できる |
| コインを足す、引く、下げる | Potion は増えも減りもしない | Cheap や Bridge はコインだけを下げ、0 より下げない。Transmute と Vineyard は 0+P のままである |
| ある額以上 | コインだけで決まり、+P の札も入る | Possession（6+P）は 5 以上だが、Apothecary（2+P）は違う |
| ある額からある額まで | +P の札は入らない | |
| コインの数を読んで何かする | Potion は数えない。Potion を読むと書く札（Apprentice）は別 | |
| 同じコスト | Potion の有無も同じでなければならない | |
| より高い、より安い | どの部分も小さくなく、どれかが大きい時だけ、より高い | 3+P は 3 より高い。3+P と 4 は、どちらも他方より高くない |

このため、Command の札と Inheritance が使える Alchemy の Action は次のものだけである（[dark_ages.md](dark_ages.md)、[empires.md](empires.md)、[adventures.md](adventures.md)、[menagerie.md](menagerie.md)）。

- Herbalist（2）: Band of Misfits、Overlord、Inheritance、Way of the Mouse。
- Apprentice（5）: Overlord。Cheap でコストが 4 になれば、Band of Misfits と Inheritance も選べる。

+P の札は、コストが下がっても Potion が残るので、どれも選べない。

### 山札の上から公開する

Golem と Scrying Pool は条件の札が出るまで、Apothecary は決まった枚数を公開する。

- 公開した札は両方が知る。処理が済むまで、山札、捨て札、手札のどれにもない。
- 公開で働く Reaction（Patron など）は、公開のたびに働く。Scrying Pool で戻した札が後の公開にもう一度出れば、2回働く（念視の泉のページ）。
- 条件の札が出るまでの公開は、1枚ずつ行う。山札が尽きたら捨て札をシャッフルして続け、公開済みの札は混ぜない。捨て札もなければ、そこで打ち切って、出た札で処理する（PDF 6 ページ目の Scrying Pool の項。Golem にも同じ一般の決まりを当てる）。
- 枚数の決まった公開で山札が足りなければ、残りの下にシャッフルした捨て札を置いてから公開する（Dominion2nd の PDF 8 ページ目、turn-structure.md の D1）。合わせても足りなければ、ある分だけを公開する。

### 場の札を山札の上に戻す効果

Alchemist と Herbalist の戻す効果は、2022 年のエラッタで、場から捨てる時の能力から、使った時の指示に変わった。ルールブックの PDF 4 ページ目の2つの項は、変わる前の規則である。今の規則では次のようになる。

- 使うたびに、そのターンの間の効果を1つ得る。Throne Room、Royal Carriage、Reckless で指示に2回従えば2つになる。札が場を離れても効果は残り、ターンの終わりに消える。
- Way などで指示を置き換えて使うと、効果は得ない。Band of Misfits などが札を場に出さずに使っても、効果は得る。
- Alchemist は Clean-up の始め（turn-structure.md の手順 10.1）、Herbalist は財宝を場から捨てる時（手順 10.3）に働く。そのため、Herbalist で Potion を動かしても Alchemist の条件は崩れない。両方を使えば、Herbalist で置く財宝が Alchemist より上になる。
- 置く順が次の手札を変えるのは、置いた枚数が引く枚数（5枚、Outpost を使ったターンは3枚）を超える時だけである。
- 置いた札は両方が知る。続けて引く手札に入ることも、相手に分かる。

### 持ち札で決まる値

- Philosopher's Stone は使う時の山札と捨て札の枚数を、Vineyard はゲームの終わりの持ち札全部を読む。
- 持ち札全部は、手札、山札、捨て札、場、脇の札と、プレイヤーのマットの札（酒場、Exile、Island、Native Village）である。Exile は Dominion-Menagerie-Rules の PDF 3 ページ目、Native Village は Seaside2nd の PDF 5 ページ目による。Inheritance の脇の札も入る（[adventures.md](adventures.md)）。Supply、廃棄置き場、Way of the Mouse の脇の札は入らない。

## カード

- **Alchemist**（コスト 3+P、Action、PDF 4 ページ目）: 2 枚引き、+1 アクション。このターンの Clean-up が始まる時に Potion の札が場にあれば、この Alchemist を山札の上に置いてよい（錬金術師のページ）。
  - 任意で、Alchemist の札ごとに決める。Potion は場に出ていればよく、その Potion を支払いに使わなくてよい（PDF 4 ページ目、ページ）。Potion が場になければ決定はない。
  - Clean-up の始めの他の効果との順は、持ち主が選ぶ（ページ）。
  - 場の札をそのターンの Clean-up で捨てない効果があっても、戻せる（ページ）。
  - Throne Room で使うと 4 枚引いて +2 アクションになるが、戻せる札は1枚なので、2つ目の効果は何もしない。
  - Golem が使った Alchemist も場にあるので戻せる。Possession のターンは操る人が決め、戻さなくてもよい。
  - Reckless の Alchemist は、山札の上に戻せば場から捨てないので、山に返らない（無謀なのページ）。
- **Apothecary**（コスト 2+P、Action、PDF 4 ページ目）: 1 枚引き、+1 アクション。その後、山札の上 4 枚を公開し、その中の Copper と Potion を全部手札に入れる（選べない）。残りは、持ち主が好きな順で山札の上に戻す。
  - 手札に入るのは、名前が Copper と Potion の札だけで、他の財宝は戻す。
  - 公開する札がなければ、引いて +1 アクションを得るだけである。残りが2種類以上の時だけ、順の決定がある。
  - 公開した札と手札に入る札は両方が知る。戻した順は持ち主だけが知る（仮定、Q-0072）。
  - Possession のターンは、順を操る人が決め、操る人も順を知る。
- **Apprentice**（コスト 5、Action、PDF 4 ページ目）: +1 アクション。手札の札を1枚廃棄する（手札があれば必須）。廃棄した札の今のコストのコイン1につき1枚引き、コストに Potion があればさらに 2 枚引く。
  - コストが 0 の札（Curse、Copper）では引かない。0+P の札（Transmute、Vineyard）では 2 枚引く。Golem（4+P）なら 6 枚である（同 4 ページ目）。
  - 読むのは廃棄する時のコストで、下げる効果があればその分少なく引く。Debt は数えない。
  - 廃棄で働く効果を先に解決してから引く。手札が空なら、+1 アクションだけである。
  - Apprentice は場にあるので、自分は廃棄できない。Possession のターンは、廃棄した札が脇に置かれ、引く枚数は変わらない。
- **Familiar**（コスト 3+P、Action・Attack、PDF 4 ページ目）: 1 枚引き、+1 アクション。他のプレイヤーは Curse を1枚、捨て札に獲得する。
  - Curse の山が空なら、引いて +1 アクションを得るだけになる。相手が複数で Curse が足りなければ、左隣から順に獲得する（使い魔のページ）。
  - Moat などで影響を受けないプレイヤーは獲得しない。Throne Room で2回使えば Curse は2枚で、反応の窓は使用ごとに開く（Q-0013）。
  - Reckless の Familiar は、1回の使用で指示に2回従う。反応の窓は1回目の前の1つだけである（無謀なのページ）。
  - Possession のターンに操られた人が使うと、当たるのは操る人で、自分の手札の Reaction で答える。Curse は操る人の獲得である。
- **Golem**（コスト 4+P、Action、PDF 4 ページ目）: Golem でない Action が2枚出るまで、山札の上から公開する。その2枚を除く公開した札（Golem を含む）を捨て、その後、出た Action を使う（ゴーレムのページ）。
  - 2枚なら持ち主が順を選んで両方を使い、1枚ならそれを使い、0枚ならそこで終わる。使うのは必須で、アクションは使わない。順の決定は、2枚の種類が違う時だけある。
  - 後で使う札は、先の札の解決の間、手札、山札、捨て札、場のどれにもない。先の札の引きやシャッフルに入らず、先の札が Throne Room でも選べない（PDF 4 ページ目、ページ）。
  - 捨てた札はもう捨て札にあるので、先の札の引きでシャッフルされることがある。
  - 場の札を数える効果は、その時に場にある札だけを数え、後で使う札は入らない（ページ）。
  - 出た札の使用は通常の使用なので、Way を選べる。Attack なら反応の窓が開く。
  - Golem は、出た札が Duration で場に残っても、使ったターンの Clean-up で捨てる（ページ）。Duration の札は、その札の決まりで残る。
  - Inheritance を買った人のターンの Estate は Action なので、Golem で出る（[adventures.md](adventures.md)）。
  - 公開した札も捨てた札も両方が知る。捨て札の一番上は偶然で決める（Q-0009）。
  - Throne Room で Golem を使うと、公開からの全部を2回行う。Possession のターンは、順を操る人が選ぶ。
- **Herbalist**（コスト 2、Action、PDF 4 ページ目）: +1 購入、+1 コイン。このターンに1度、財宝を場から捨てる時に、その札を山札の上に置いてよい（薬草商のページ）。
  - 任意である。札はいったん捨ててから動かす（ページ）。いつ使った財宝でもよく、前のターンから残る Duration の財宝も、捨てるターンに対象になる。捨てる以外の形で場を離れる札は対象にならない。
  - 効果1つにつき財宝1枚である。ある財宝で置かなければ、同じ効果を別の財宝に使える（仮定、Q-0070）。
  - 2回従えば、+2 購入と +2 コインと、財宝2枚分の効果になる。
  - Reckless の財宝を山札の上に置くと、山に返らずに済む（無謀なのページ）。
  - Possession のターンは、操る人が置くかどうかを決める（PDF 3 ページ目の例）。
- **Philosopher's Stone**（コスト 3+P、Treasure、PDF 4 ページ目）: 使う時に、山札と捨て札の枚数の合計を 5 で割り、切り捨てた数のコインを得る。
  - 値は使った時に決まり、後で枚数が変わっても変わらない。手札、場、脇、マットの札は数えない（賢者の石のページ）。Stone を何枚も使えば、それぞれで数える。
  - 山札の順は変えない。持ち主は、数える時に捨て札の中身を見られる（同 4 ページ目、賢者の石のページ、Q-0071）。Possession のターンは、操る人も見る。
  - 得たコインは両方が知る。
  - まとめて出すモードでは出さない（読み、Q-0006 と同じ考え方）。出す順で値が変わるからである。Cursed Gold は使うと Curse を捨て札に獲得するので、先に出すと Stone の数える枚数が1枚増える（9 枚なら、1 コインが 2 コインになる）。どちらを先に出すかは持ち主が決める。
  - 財宝なので、Mine、Herbalist、Transmute の財宝になる。Throne Room では使えない。Reckless では2回数えて2回分を得る。
- **Potion**（コスト 4、Treasure、PDF 2 ページ目）: 基本の財宝である。使うとコインの代わりに Potion を1つ得る。決定が要らず持ち主に害もないので、まとめて出すモードで出す（Q-0006 のユーザーの決定）。コストに Potion はないので、4 以下を獲得する効果で得られる。
- **Scrying Pool**（コスト 2+P、Action・Attack、PDF 6 ページ目）: +1 アクション。使った人から手番順に、各プレイヤーが山札の一番上を公開し、使った人がその札を捨てるか戻すかを1人ずつ決める。その後、使った人は Action でない札が出るまで公開し、公開した札を全部手札に入れる（必須）。
  - Moat などで影響を受けない相手は公開しない。使った人自身の分は行う。
  - 山札も捨て札もないプレイヤーは何もしない。Action しか残っていなければ、全部を手札に入れる。
  - 手札に入れることは引くことではない（念視の泉のページ）。自分の山札の上に戻した札は、後の公開にもう一度出る。
  - 複数の種別を持つ札は、Action があれば Action である。Inheritance を買った人のターンの Estate も Action である。
  - 公開した札は両方が知り、戻した札の位置と手札に入った札も相手に分かる。
  - Throne Room では全部を2回行い、反応の窓は使用ごとに開く。Reckless では1回の使用で2回従い、窓は1つである（無謀なのページ）。
  - Possession のターンは操る人が決める。操る人の山札の上の札の行き先も、操る人が決める。
- **Transmute**（コスト 0+P、Action、PDF 6 ページ目）: 手札の札を1枚廃棄する（手札があれば必須）。廃棄した札の種別に応じて捨て札に獲得する。Action なら Duchy、Treasure なら Transmute、Victory なら Gold である。
  - 複数の種別があれば、当てはまるものを全部、この順で獲得する。Curse では何も得ない。
  - 獲得する山が空なら、その分だけ得ない。
  - 種別は廃棄した時のものである。Inheritance を買った人のターンの Estate は、Duchy と Gold になる。
  - Possession のターンは、廃棄した札を脇に置き、獲得は操る人に行く。
- **University**（コスト 2+P、Action、PDF 6 ページ目）: +2 アクション。コストが 5 以下で Potion のない Supply の Action を1枚、捨て札に獲得してよい。
  - 任意である。空の山は選べず、選べる札がなければ決定はない。
  - Action があれば、他の種別を持つ札も獲得できる。Inheritance を買った人のターンは、Supply の Estate も選べる。
  - コストを下げる効果で 5 以下になった札は選べる。+P の札は、下げても選べない。
  - Possession のターンは、獲得が操る人に行く。
- **Vineyard**（コスト 0+P、Victory、PDF 6 ページ目）: ゲームの終わりに、持ち主の Action の枚数を 3 で割り、切り捨てた数だけの点になる。Vineyard の1枚ごとに同じ点である。2人戦の山は 8 枚（Dominion2nd の PDF 3 ページ目）。
  - 種別に Action を含む札を全部数える。持ち札の範囲は、上の「持ち札で決まる値」にある。
  - ゲームの終わりは誰のターンでもないので、Inheritance の Estate は Action に数えない（[adventures.md](adventures.md)）。脇の受け継いだ札は、Action として数える。
  - Vineyard は Action でも Treasure でもないので、Trait は付かない。
- **Possession**: コスト 6+P、Action（PDF 5 ページ目から 6 ページ目、2 ページ目）。使った人を「操る人」、追加のターンを行う人を「操られた人」と呼ぶ。2人戦では、操られた人は相手である。

### Possession の出典

Possession の効果は、2023 年に出たエラッタで変わった。手元の Alchemy のルールブックは変わる前の版で、オンラインの対局は変わった後の規則で動く。リポジトリは現行版だけを実装する（[ADR 0006](../../adr/0006-current-edition-only.md)）。そのため Possession は、ユーザーが 2026-12-16 に貼った日本語のドミニオン wiki の Possession のページ（2026-11-14 の版。以下「wiki のページ」）に従う。このページはリポジトリに入れない（`sources/` の下、[ADR 0007](../../adr/0007-external-sources-stay-local.md)）。wiki のページは公式の文書ではなく、遊ぶ人たちが今の規則をまとめた説明である。今の版の規則としてそれに従うのは、ユーザーの指示による。そのため、wiki のページとルールブックが食い違う所では、エンジンは wiki のページの方を実装する。

### Possession の今の規則

各項目に、出典（wiki のページ、ルールブック、その両方）を書く。

1. 使うと、このターンが完全に終わった後（Clean-up で捨てて次の手札を引いた後）に、操られた人が追加のターンを1回行う。出典は両方（PDF 5 ページ目）。テスト `possession_gives_a_turn_after_this_one_that_the_possessor_decides`。
2. 1つのターンに何回使っても、得る追加のターンは1回である。2枚使っても、Throne Room で2回使っても同じ。出典は wiki のページ（2023 年のエラッタ）。ルールブックの PDF 6 ページ目は、使った回数だけ追加のターンが増えるとしていて、これは古い規則である。テスト `two_possessions_in_one_turn_give_one_possessed_turn`、`throne_room_on_possession_gives_one_possessed_turn`。
3. その追加のターンが操られた人の2回続けての追加ターンになる時は、そのターンを行わない。「続けて」はターンが行われる順で数える。直前のターンが同じ人の追加ターン（Outpost のターンでも Possession のターンでも）なら行わず、直前が相手のターンなら行う（相手の Possession のターンの直後でもよい）。エンジンは、待っているターンを取る時に判定し、行わないターンは列から外す。出典は wiki のページで、ページの3人戦の例は、ある人の Possession のターンの直後に別の人の Possession のターンを行う。間に相手のターンがあれば続きが切れることは、ページが直接書かない読みである（Q-0017）。ユーザーが提供した、追加ターンに関する 2023 年のエラッタのページ（2025-03-04 の版。以下「エラッタのページ」）も、Possession の今の文面と、1ターンに1回だけになったことを書き、そのコメント欄の例は、同じ人に Possession のターンと Outpost のターンが待つ時、Possession のターンを先にすれば両方を行い、Outpost のターンを先にすれば Possession のターンは行わない、と数える。これは、制限を取る時に判定し、ターンの順で数える、この読みと合う。同じコメント欄には、2人の Possession のターンの間に操る人のターンが挟まれば制限にかからない、という書き込みもあり、Q-0017 の選択肢 A に合う。テスト `a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken`、`a_possessed_turn_after_the_other_player_s_turn_is_taken_after_an_outpost_turn`、`possessed_turns_of_the_two_players_may_follow_each_other`、型のテスト `the_queue_takes_the_turn_the_page_s_rule_takes`（`engine/src/turn.rs`）。
4. 操る人はそのターンの間、操られた人が見てよい札を全部見る。Clean-up で引いた次の手札も見る。カードの効果で操られた人が見る札（Sentry で見る山札の上、Harbinger で調べる捨て札）も見る。前のターンまでに操られた人だけが見た札と、効果で調べない捨て札の中身は見ない。例外は、操られた人が今も見てよいマットと脇の裏向きの札（Native Village、Haven）で、前のターンに置いたものも見る（PDF 5 ページ目、Q-0062）。出典は両方（PDF 5 ページ目、3 ページ目の例）と、Q-0010 のユーザーの回答（選択肢 A、2026-12-16）。テスト `the_possessor_sees_the_possessed_hand_and_holds_the_choices`、`the_possessor_sees_the_next_hand_drawn_in_the_clean_up`、`the_possessor_sees_the_discard_pile_harbinger_looks_through`。
5. 操る人が、操られた人の決定を全部行う。出典は両方（PDF 5 ページ目）。テスト `a_caller_asks_the_possessor_and_its_observation_holds_what_it_may_know`。
6. そのターンは操られた人のターンで、カードの「あなた」は操られた人を指す。操られた人の Caravan の次のターンの効果はそのターンの始めに働き、Outpost の追加ターンの制限（同じ人の3回続けてのターン）でも、そのターンは操られた人のものに数える。出典は両方（PDF 5 ページ目）。テスト `caravan_in_a_possessed_turn_draws_for_the_possessed_player_next_turn`、`outpost_in_the_turn_after_a_possessed_turn_gives_no_turn_but_a_hand_of_three`。
7. 操られた人が得るはずの札は、操る人が得る。置く場所は、効果が指す場所（手札、山札の上）ではなく、その札のふだんの獲得先である。エンジンが受け入れるカードはどれも、ふだんは捨て札に得るので、操る人の捨て札に行く。獲得の窓は操る人のものである。出典は両方（PDF 5 ページ目はどこへ行くはずでも捨て札、wiki のページはその札のふだんの獲得先で、手札や山札の上に得る札の例を挙げる）。基本セットで獲得するカードはどれも確かめた。テスト `a_card_bought_in_the_possessed_turn_goes_to_the_possessor`（買う）、`mine_in_a_possessed_turn_sets_aside_the_treasure_and_the_possessor_gains_the_new_one`、`artisan_in_a_possessed_turn_gains_for_the_possessor_and_puts_back_one_of_p1_s_cards`、`bureaucrat_in_a_possessed_turn_gains_for_the_possessor_and_hits_it`、`bandit_in_a_possessed_turn_gives_the_possessor_the_gold_and_trashes_its_treasure`、`workshop_in_a_possessed_turn_gains_for_the_possessor`、`remodel_in_a_possessed_turn`、`witch_in_a_possessed_turn_curses_the_possessor`（Curse を得るのは相手である操る人で、自分の獲得として得る）。
8. 獲得した札を後で読む効果には、操られた人は何も得なかったことになる。出典は wiki のページ。基本セットにも試金石の4種にも、獲得した札を読むカードはない。エンジンの獲得の手順は、操る人に回した獲得を、頼んだ効果に「何も動かなかった」として返す。テスト `a_gain_redirected_to_the_possessor_tells_the_effect_its_player_gained_nothing`。
9. 購入した時に働く効果は操られた人に、獲得した時に働く効果は操る人に働く。出典は wiki のページ。受け入れるカードにはどちらもない。獲得の窓が操る人のものであることは 7 のとおり。
10. 操られた人がそのターンに得るトークンは、操られた人のものである。Debt だけは操る人が得る。出典は両方（PDF 5 ページ目も、Debt の他のトークンは操る人に行かないと書く）。受け入れるカードにトークンを与えるものはないので、手順を直接動かすテストと、Possession のターンの中で手順を動かしてゲームの終わりまで進めるテストで確かめた。テスト `victory_tokens_of_a_possessed_turn_stay_with_the_possessed_player`、`victory_tokens_got_in_a_possessed_turn_count_for_the_possessed_player_at_the_end`。購入のコストの Debt（`turn.rs` の `pay`）は操る人の Debt になり、Debt の返済も操る人が行う（テスト `in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt`、`engine/src/cards/empires/overlord.rs`）。
11. 操られた人の札が廃棄されると、廃棄として扱い（廃棄で働く効果は働く）、その後で脇に置き、そのターンの Clean-up の後で操られた人の捨て札に置く。戻すことは獲得ではなく、捨てる動作でもない（捨てる時に働くカードは働かない）。操られた人のものでない札は脇に置かない。出典は両方（PDF 5 ページ目、3 ページ目の例。順と、捨てる動作でないことは wiki のページ）。エンジンは脇に置くことを廃棄の移動の中で行い、その後で廃棄の窓を開く。wiki のページでは、札がいったん廃棄置き場に入り、脇に置くことは操る人が他の廃棄の効果と順を選ぶ効果である。受け入れるカードには廃棄の窓で廃棄置き場から札を動かすものがないので、結果は同じになる（`zones.rs` の `trash_for` に、そうしたカードを受け入れる時の印を書いた）。脇の札を捨て札に戻す時は、捨てる時の窓を開かない。テスト `trashed_cards_are_set_aside_and_return_after_the_clean_up`、`sentry_in_a_possessed_turn_shows_the_possessor_the_cards_and_sets_the_trashed_one_aside`、`bandit_in_a_possessed_turn_gives_the_possessor_the_gold_and_trashes_its_treasure`（操る人の財宝は廃棄置き場に残る）。脇の札を戻す順は Q-0015 の仮定のまま。
12. 操られた人が使った Attack は操る人に当たり、操る人は自分の手札の Reaction で答える。出典は両方（PDF 5 ページ目）。テスト `militia_in_a_possessed_turn_hits_the_possessor`、`the_possessor_answers_the_attack_with_its_own_moat`。
13. ゲームの終わりは各ターンの終わりに判定する。Possession を使ったターンでゲームが終われば、Possession のターンは行わない。Possession のターンの終わりで終われば、その後のターンも行わない。出典は両方（PDF 6 ページ目）。テスト `no_possessed_turn_follows_the_turn_that_ends_the_game`、`the_game_ends_inside_a_possessed_turn`。
14. 追加のターンは、同点の時に比べるターンの数に入れない。出典は両方（PDF 6 ページ目、Seaside2nd の PDF 5 ページ目、wiki のページのコメント欄の回答）。テスト `the_possessed_turn_does_not_count_for_the_tie_breaker`。
15. Possession は Duration ではなく、使ったターンの Clean-up で捨てる。Throne Room で使っても、Throne Room は場に残らない。Attack でもない。出典は両方（PDF 6 ページ目）。テスト `possession_is_discarded_in_the_clean_up_of_its_own_turn`、`throne_room_on_possession_gives_one_possessed_turn`、`possession_is_no_attack_and_opens_no_reaction_window`。
16. 操られたターンに Outpost を使うと、操られた人が自分の追加ターンを得て、そこでは自分で決める（操られたターンとその Outpost のターンは2回続けてのターンで、3回にはならないので行う。エラッタのページ）。操られたターンに Possession を使うと、操られた人が左隣（2人戦では操る人）を操る。出典は両方（PDF 5 ページ目、6 ページ目）。テスト `outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own`、`possession_in_a_possessed_turn_possesses_the_possessor`。
17. 同じターンに Outpost と Possession を使うと、Outpost のターンが先である（PDF 5 ページ目。両方のページの決まりでも、ターンのプレイヤーの追加ターンが先）。別のターンに予約された追加ターンは、両方のページの決まりに従い、直前のターンのプレイヤーのものから行い、1人に複数あればその人が選ぶ。2人戦で Outpost と Possession だけなら、その人がどの順を選んでも行うターンは同じで、エンジンは予約された順で選ぶ（型のテスト `the_queue_takes_the_turn_the_page_s_rule_takes`）。全部を予約された順に行う決まりは、Outpost の 2023 年の制限があると、違うターンを選ぶ（最小の例は Q-0011 とテスト `an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`）。エンジンはページの決まりを実装し、ユーザーはこのままでよいと答えた（Q-0011）。出典は両方とページ。テスト `possession_and_outpost_in_one_turn_take_the_outpost_turn_first`。
