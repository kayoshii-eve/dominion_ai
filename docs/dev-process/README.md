# 開発の進め方

この文書は、このリポジトリで作業がどう main に入るかを定める。元になっているのは [docs/brief.md](../brief.md) の「開発体制」の節である。

## 作業の単位

- 1つの作業単位（unit）に、1つのブランチと1つの git worktree を割り当てる。ファイルを書く子エージェントは、それぞれ別の worktree で動く。同じ作業ツリーで並走させない。
- ブランチ名は `m<マイルストーン>/<unit名>` とする。例: `m0/scaffold`、`m1/base-set`。
- 作業単位ごとに、書いてよいパス（SCOPE）が決まっている。SCOPE の外のファイルは変えない。必要になったら、報告に書いて統括に渡す。

## 変更が main に入るまで

1. 作業者は、ブランチを main から切り、そこにコミットして push する。
2. main に対する pull request を1本出す。ready の状態で出し、draft にはしない。タイトルは Conventional Commits の形にする。本文は [.github/pull_request_template.md](../../.github/pull_request_template.md) の見出し順に書く。
3. GitHub Actions の `ci` が通る。落ちたら、同じブランチに新しいコミットを足して直す。push 済みのコミットは force-push も rebase もしない。
4. 変更を書いていない別のレビュー役のエージェントが、判定を pull request のコメントに書く。
5. CI が通り、レビュー役が承認したら、統括が、承認された head のコミットそのものを fast-forward の push で main に入れる。統括は main のチェックアウトで `git push origin <head の SHA>:refs/heads/main` を実行する。main が head の祖先でない時は、先にブランチへ main をマージし、CI とレビュー役の承認をやり直す。入るのは、いつもレビュー役が承認した SHA である。作業者は自分の pull request をマージしない。
   - push の前に、統括は入れる範囲のコミットの作者とコミッターのアドレスを読み、noreply のアドレス（`<id>+<account>@users.noreply.github.com` の形）以外が1つでもあれば止める。同じ範囲に `sources/` 配下のパスと PDF がないことも確かめる。
   - push の後に、pull request が MERGED になったことと、GitHub に表示される作者のアドレスを読む。
   - GitHub の squash やマージのボタンは使わない。2026-12-16 に、その方法でアカウントの主メールが公開履歴に書かれた。同じ日にアカウントのメール非公開設定を有効にしたが、この決まりは変えない。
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

## CI の検査を足す

CI の入口は `ci/run.sh` だけである。検査を足す時は、`ci/checks/NN-名前.sh` を新しく置いて実行権限を付ける。`ci/run.sh` やワークフローは変えない。名前の付け方と前提は [ci/README.md](../../ci/README.md) に書いてある。

## 検証の書き方

pull request の Verification には、実行したコマンドとその結果を書く。数値には測り方（コマンド、回数）を添える。測っていないものは「未測定」と書く。落ちた手順を、通ったことにして書かない。
