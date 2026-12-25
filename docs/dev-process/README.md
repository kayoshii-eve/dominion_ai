# 開発の進め方

この文書は、このリポジトリで作業がどう main に入るかを定める。元になっているのは [docs/brief.md](../brief.md) の「開発体制」の節である。

## 作業の単位

- 1つの作業単位（unit）に、1つのブランチと1つの git worktree を割り当てる。ファイルを書く子エージェントは、それぞれ別の worktree で動く。同じ作業ツリーで並走させない。
- ブランチ名は `<種類>/<unit名>` とする。種類は、マイルストーンの作業なら `m<マイルストーン>`（例: `m1/base-set`）、文書だけの作業なら `docs`、道具なら `tools`、CI なら `ci`、AI の作業なら `ai`、すでに main に入った作業の直しなら `fix`（例: `fix/docs-current-c-1`）である。
- 作業単位ごとに、書いてよいパス（SCOPE）が決まっている。SCOPE の外のファイルは変えない。必要になったら、報告に書いて統括に渡す。

## 変更が main に入るまで

1. 作業者は、ブランチを main から切り、そこにコミットして push する。
2. main に対する pull request を1本出す。push を重ねる間は draft にしておき、最後の head で ready にする（`gh pr ready <番号>`）。書き間違いの4つのジョブは、ready になってから走る。タイトルは Conventional Commits の形にする。本文は [.github/pull_request_template.md](../../.github/pull_request_template.md) の見出し順に書く。
3. GitHub Actions の8つの検査（下の「CI」の節の表のジョブ）がすべて pass する。`gh pr checks <番号>` で8つを読む。1つでも欠けているか、取り消された（cancelled）なら、失敗として扱う。落ちたら、同じブランチに新しいコミットを足して直す。push 済みのコミットは force-push も rebase もしない。
4. 変更を書いていない別のレビュー役のエージェントが、判定を pull request のコメントに書く。
5. CI が通り、レビュー役が承認したら、統括が、承認された head のコミットそのものを fast-forward の push で main に入れる。統括は main のチェックアウトで `git push origin <head の SHA>:refs/heads/main` を実行する。main が head の祖先でない時は、先にブランチへ main をマージし、CI とレビュー役の承認をやり直す。入るのは、いつもレビュー役が承認した SHA である。作業者は自分の pull request をマージしない。
   - push の前に、統括は入れる範囲のコミットの作者とコミッターのアドレスを読み、noreply のアドレス（`<id>+<account>@users.noreply.github.com` の形）以外が1つでもあれば止める。同じ範囲に `sources/` 配下のパスと PDF がないことも確かめる。
   - push の後に、pull request が MERGED になったことと、GitHub に表示される作者のアドレスを読む。
   - GitHub の squash やマージのボタンは使わない。その方法では、アカウントの主メールが公開履歴に書かれたことがある。アカウントのメール非公開設定は有効だが、この決まりは変えない。
   - squash は、レビュー役が判定を記録したコミットの SHA を、誰もレビューしていないコミットに置き換える。判定は SHA に対して記録されるので、この点でも使わない。

## 決まりごと

- コード、識別子、コードのコメント、コミットメッセージ、pull request のタイトルと本文は英語で書く。`docs/` の文章は日本語で書く。
- 課題は、このリポジトリの GitHub Issues に起票する。
- `sources/` は手元だけに置き、git に入れない。CI の `00-repo-hygiene.sh` が、`sources/` の追跡（大文字小文字を問わない）と 1 MB を超える追跡ファイルを検出して落とす。この検査は、git 自体が失敗した時も落ちる。理由は [ADR 0007](../adr/0007-external-sources-stay-local.md) にある。
- カードの文面と画像はリポジトリに入れない。載せてよいのは、名前、コスト、種別などの事実と、私たちの言葉で書いた効果の記述である（[ADR 0007](../adr/0007-external-sources-stay-local.md)、[docs/brief.md](../brief.md) の「残すもの」）。
- ルールが公開された裁定で決まらない時は、黙って推測しない。信じる読みを選び、コードやデータの近くに仮定と明記する。そのうえで、問いを [docs/rules/open-questions.md](../rules/open-questions.md) に足す。経緯は [ADR 0005](../adr/0005-rules-authority.md) にある。

## ダウンロードした資料を push しない

`tools/hooks/pre-push` は、`sources/` 配下のパスか PDF（拡張子の大文字小文字を問わない）を含むコミットの push を拒否する。ルールブックの PDF、Wiki の書き出し、対戦ログはユーザーが再頒布できないためである（[ADR 0007](../adr/0007-external-sources-stay-local.md)）。CI の `00-repo-hygiene.sh` も、追跡されている PDF と `sources/` のパス（大文字小文字を問わない）を検出して落とす。

clone したら、リポジトリのルートで次のコマンドを1回実行して入れる。

```
install -m 755 tools/hooks/pre-push "$(git rev-parse --git-common-dir)/hooks/pre-push"
```

worktree は同じ `hooks/` を共有するので、1回で足りる。このリポジトリでは `git push --no-verify` と `git add -f` を使わない。フックが拒否したら、push を止めて統括に報告する。

## CI

CI の入口は `ci/run.sh` だけである。pull request への push のたびに、GitHub Actions の `ci` が8つのジョブを並べて走らせる。下書き（draft）の間は、書き間違いの4つを除く4つだけを走らせる。ジョブは検査の「組」に1つずつあり、`ci/run.sh --part <組> --parts 8` を実行する。検査は、`# ci-part: <組>` の行で自分の組を名乗る。名乗らない検査は `rest` に入る。

| ジョブ | 検査 |
| --- | --- |
| `ci (engine)` | `30-engine.sh`: エンジンの書式、警告のない check、テスト、カード番号を main と比べる。`33-engine-format.sh`: `engine/` と `python/` の、git が追跡する Rust ファイルと、追跡していないが無視されていない Rust ファイルの書式（`cargo fmt` が届かないカードのファイルも含む。ビルドの出力は `.gitignore` が無視するので読まない） |
| `ci (engine-runs)` | `32-engine-games.sh`: release ビルドの self-check、観測の検査、呼び出し側の例 |
| `ci (mutations-1)` から `ci (mutations-4)` | `31-engine-mutations-K.sh`（K は 1 から 4）: コンパイラかテストが拒むべき書き間違いを4つに分けた K 番目（`check_mutations.sh --shard K/4`） |
| `ci (python)` | `40-python.sh`: Python パッケージ |
| `ci (rest)` | `00-repo-hygiene.sh`、`10-cards.sh`、`20-prototype-rust.sh`、`21-prototype-python.sh`、`34-engine-mutation-shards.sh`（書き間違いの分け方の検査。下を見る） |

- どの検査もちょうど1つの組に入る。検査が名乗る組の数がワークフローのジョブの数と違うと、どのジョブも落ちる。どの検査も入らない組のジョブも落ちる。だから、どのジョブも走らせない検査は生まれない。
- 下書きの pull request への push は `engine`、`engine-runs`、`python`、`rest` を走らせる。「ready for review」にすると、同じコミットで `mutations-1` から `mutations-4` が走り、8つがそろう。下書きでない pull request への push は8つとも走らせる。同時に走れるジョブは20で、書き間違いの4つが1回の実行の機械時間の大半を占めるので、まだ入れないコミットでは走らせない。
- 新しい push は、同じ pull request の同じ組の古いジョブだけを取り消す。
- main への push では `main.yml` が、そのコミットの8つの組がすべて pass しているかを `ci/landed.sh` で GitHub に聞く。pass していれば何も走らせない（main に入れるのは、pull request で8つが pass したコミットそのものである）。1つでも欠けているか、答えが得られなければ、`ci.yml` の8つを走らせる。
- エンジンのテストは `[profile.test]` の `opt-level = 1` 、`lto = "off"`、`debug = 0` でビルドする。debug assertions と overflow checks は `dev` と同じく有効である。`lto = "off"` は、少し書き換えた後の作り直しを速くし、テストの実行を遅くする。だから全部のテストを1回走らせる `30-engine.sh` だけは `CARGO_PROFILE_TEST_LTO=false`（クレートの中の ThinLTO）にする。
- 書き間違いの検査（`engine/check_mutations.sh`）は、ワーカーを並べて走らせ、ワーカーの数と各ワーカーの cargo のジョブ数の積を `CHECK_THREADS`（未設定なら使える並列数、上限 12）以下に保つ。ワーカーは `CHECK_THREADS` と 6 の小さい方で、`MUTATION_JOBS` で変えられる（`CHECK_THREADS` を超えない）。選んだ2つの数を最初に印字する。
- 書き間違いは 1,100 件を超える（`./check_mutations.sh --list` で数えられる）。ワーカーは、自分の1つのパスに置いたクレートの `src` を1件ずつ写しのものに丸ごと入れ替えて、ビルドする。パスが同じなので rustc の incremental の状態が次の件に引き継がれ、作り直すのは変わった所だけになる。1つ前の件が変えた所も元に戻すために作り直すので、ワーカーは、同じファイルを書き換える件を続けて調べる。そのためにワーカーの中だけ `CARGO_INCREMENTAL=1`（CI の既定は 0）、`CARGO_PROFILE_TEST_DEBUG=0`、`CARGO_PROFILE_TEST_LTO=off` を指定する。`lto = off` が要るのは、指定しないと、コード生成の単位をまたぐ ThinLTO を毎回やり直して、時間の大半がそこにかかるからである。最適化の段（`opt-level = 1`）、debug assertions、overflow checks は変えない。
- 次の行は FAIL になる: 書き換えが何も変えない。書き換えが、写しの `engine/` と `data/` のうち `engine/src` の外を変える、作る、消す（ワーカーがビルドするのは `src` だけである）。ビルドの場所の `src` が写しと違う。cargo がライブラリをコンパイルし直した記録がない（ビルドが失敗した時は、build script を走らせた記録でよい）。ビルドかテストが `MUTATION_TIMEOUT` 秒（既定 900）を超える。何も変えていないクレートが、同じパスで同じパターンを印字するか、ビルドやテストに失敗する。ワーカーが途中で止まる。各ワーカーは最初の件の前と最後の件の後に、変えていないクレートを自分の行と同じ形でビルドする。テストは、最初は自分の行の絞り込みを全部まとめて走らせ、最後は一番早く終わったテストの行の絞り込みだけを走らせる。他のテストにだけ出る壊れ方は、最後の回では見えない。同じチェックアウトで同時に走れるのは1回だけで、2回目は状態 2 で止まる（`engine/target/mutations.lock` を flock で持つ。走らせたプロセスがすべて終われば外れるので、強制終了の後に消すものはない）。
- 1つのジョブにまとめると、CI の1回の実行の待ちをこのジョブが決めるので、分け前に分けて並べる。`check_mutations.sh --shard K/N`（K は 1 から N）は、リストの順に数えて K 番目の分け前の書き間違いだけを用意して調べる。テストの絞り込みを持つ行（テストをビルドして走らせるので遅い）と `cargo check` だけの行は、種類ごとに、種類の中の順位で配る。`cargo check` の行は順位 r を `r mod N + 1` 番目に、テストの行は順位 r を `N - r mod N` 番目に置く。どの分け前にも両方の種類が同じ数（1つ違いまで）入り、余りの1行は種類ごとに反対の端に行く。配り方はリストの順だけで決まるので、行の数が変わっても動く。`--shard` なしでは全部を調べる。各書き間違いの秒数は、最後に `seconds INDEX NAME: 秒` の行で出る。
- 書き間違いを落とさない仕組み: `check_mutations.sh --list [--shard K/N]` は、調べずに `INDEX NAME` を印字する。`34-engine-mutation-shards.sh` は、`31-engine-mutations-K.sh` が K = 1 から N までちょうど揃い、どれも自分の組 `mutations-K` と `--shard K/N`（N は共通）を名乗ることと、N 個の分け前を合わせてリストの順に直すと全体のリストにちょうど1回ずつ入ることを確かめる。分け前の数を変える時は、`31-engine-mutations-K.sh` の組と N、ワークフローの `matrix.part`、この節の数を一緒に変える（変え忘れると、この検査か `ci/run.sh` の組の数の検査が落ちる）。書き間違いの行を足すだけなら、どれも変えなくてよい。
- 手元で1つの分け前を走らせるには、`cd engine && CHECK_THREADS=4 ./check_mutations.sh --no-unit-tests --shard 2/4`（`bash ci/run.sh --part mutations-2` でも同じ）。分け前の一覧は `./check_mutations.sh --list --shard 2/4`。
- 同じ入力で合格した分け前は、もう一度走らせない。入力に数えるのは、コミットの一番上にあるファイルとディレクトリのうち `ci/mutation-inputs.sh` が「読まない」と名指しした物（文書、Python、プロトタイプ、道具）を除く全部と、コンパイラと、ランナーのイメージの版である。`engine/` の中では、`check_mutations.sh` が写しに入れない `examples` と `tests` なども名指しして除く。新しく足した物は、名指しするまで入力に数える。エンジンのビルドかテストが名指しした物を読むようにする時は、名指しから外す。`ci/mutation-inputs.sh` が入力の全部から1つの語を作り、分け前が合格した時だけ、その語を名前にした artifact を30日残す。次に同じ語の分け前を走らせるジョブは、どのブランチの物でも（フォークの物を除く）、その記録の実行の URL を印字して終わる。文書、Python、エンジンの例だけを変えた pull request では、前に入ったコミットの記録が当たる。記録がないか、GitHub が答えなければ、ふつうに走る。
- 1つの分け前のジョブは 3 分 10 秒から 4 分 10 秒で終わる（221 件。2026-12-22 の実行 51048687195 の、各ジョブの始まりから終わりまで）。その実行の `seconds` の行の合計は、1つの分け前で 298 秒から 432 秒である（4 つのワーカーが並んで数えた秒の和）。
- 4つの分け前のジョブは、`Swatinem/rust-cache` の `shared-key: mutations` で1つのキャッシュを分け合う（ほかの組は `key` に組の名前を使い続ける）。
- main にはブランチ保護がなく、必須のチェックは設定されていない（`gh api repos/kayoshii-eve/dominion_ai/branches/main/protection --jq '.required_status_checks.contexts'` が 404 `Branch not protected` を返す。2026-12-19 に確かめた）。設定するなら、上の表の8つのジョブ名で挙げ、ジョブを分けたり足したりした時は挙げ直す。
- `obscheck` と `selfcheck` の例は、対局や組をスレッドに分けて走らせる。数は環境変数 `CHECK_THREADS`（正の整数）で決まり、未設定なら使える並列数（上限 12）になる。印字される行（`seconds` の行を除く）と終了コードは、スレッドの数に依らない。1 を指定しても、1つのワーカーが同じ経路で走る。
- 目安: 1回の実行（最初のジョブの始まりから最後のジョブの終わりまで）を5分以内に保つ。実行 51035707795 は 5 分 13 秒で、一番長いジョブは `ci (python)` の 5 分 12 秒だった。合否の条件ではなく、待ち時間の目安である。ランナーの速さは実行ごとに大きく変わる（同じテストが2倍近く遅い実行があった）。
- CI は現在の stable コンパイラでビルドする（固定していない）。警告を拒む check（`RUSTFLAGS="-D warnings" cargo check --locked --all-targets`）は、新しいコンパイラが使われていないコードをもっと見つけると、コードを変えなくても落ち始めることがある。README が示す最小の版 1.85 では、普通の `cargo check` は通るが、警告を拒む check は通らない（`is_set`（`card.rs`）と `FRAME_MAX`（`frame.rs`）の2つが使われていないと判定される。1.85 は `const` の検査の中だけで使われた項目を使われていないと数える）。
- 手元では、全部を `bash ci/run.sh` で、1つの組を `bash ci/run.sh --part engine` で、1つの検査を `bash ci/checks/30-engine.sh` で走らせる。

検査を足す時は、`ci/checks/NN-名前.sh` を新しく置いて実行権限を付ける。組を名乗らなければ `rest` に入るので、`ci/run.sh` やワークフローは変えなくてよい。長い検査を別のジョブにする時は、新しい組を名乗らせ、ワークフローの `matrix.part` に同じ名前を足す。名前の付け方と前提は [ci/README.md](../../ci/README.md) に書いてある。

## 検証の書き方

pull request の Verification には、実行したコマンドとその結果を書く。数値には測り方（コマンド、回数）を添える。測っていないものは「未測定」と書く。落ちた手順を、通ったことにして書かない。
