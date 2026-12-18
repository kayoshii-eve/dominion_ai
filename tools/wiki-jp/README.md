# tools/wiki-jp: 日本語 Dominion Wiki を、ゆっくり開いて写す道具

日本語の Dominion Wiki（`https://wikiwiki.jp/dominiondeck/`）の通常のページを、自分のマシンに写す道具である。決まりは [ADR 0011](../../docs/adr/0011-japanese-wiki-polite-crawler.md) にある。**実行するのはユーザーだけである。** エージェントは、この道具を実行しない。この道具を作った時にも、実際のサイトには一度も接続していない。テストは、127.0.0.1 の偽のサーバーに対してだけ走る。

Python 3.12 の標準ライブラリだけで動く。コマンドは次の 4 つである。

| コマンド | 内容 |
| --- | --- |
| `probe` | 要求は多くても 3 回（robots.txt、サイトマップ索引、トップページ）。何も保存せず、結果を表示する |
| `fetch` | ページを集めて保存する |
| `status` | 保存した件数、これから辿るページの数、停止記録を表示する。要求は出さない |
| `clear-stop --reason 理由` | 停止記録を消す。理由は `events.log` に残る |

## 守る決まり

どれも、旗では外せない。右の列のテストが、決まりを破ると落ちる。

| # | 決まり | テスト |
| --- | --- | --- |
| 1 | 毎回、最初の要求は robots.txt。`Disallow` に当たる URL は要求しない。`Crawl-delay` が間隔より長ければ、それに従う | `test_r01_*` |
| 2 | 1 つのホストに GET だけ。Cookie なし。リダイレクトは自動で追わず、同じホストの許された場所への 1 回だけ追う | `test_r02_*` |
| 3 | 10 秒以上（下限 5 秒）に 0 〜 3 秒を足す。3 秒より遅い応答の後は 60 秒待つ。2 回続けたら止まる | `test_r03_*` |
| 4 | 403、429、5xx、HTML でない本文、確認画面かメンテナンス画面は、再試行せずに止まる。404 と 410 は 3 回続けたら止まる。停止記録がある間は、何も要求しない | `test_r04_*` |
| 5 | 1 回の実行は 1000 ページまで。既定の時間帯は現地時間の 01:00-07:00。外では要求しない | `test_r05_*` |
| 6 | 保存済みのページは、二度と要求しない。実行は同時に 1 つだけ | `test_r06_*` |
| 7 | クエリ付き、別のホスト、Wiki の外、画像などの添付、コメントのページ、`:` で始まるページは要求しない | `test_r07_*` |
| 8 | 保存の前に、フォームと、class か id に `comment` を含む要素を取り除く。保存先は `sources/` の中だけ | `test_r08_*` |
| 9 | User-Agent は `polite-research-crawler/0.1 (...)`。ブラウザを装わない | `test_r09_*` |
| 10 | 要求ごとに `requests.log` へ 1 行 | `test_r10_*` |

テストは `uv run tools/wiki-jp/test_crawl.py` で走る。

## ユーザーの手順

リポジトリのルートで、1 行ずつ実行する。保存先は `sources/wiki-jp-crawl/` で、git には入らない。`--contact` は、自分の連絡先として添えたい文があれば付ける。付けなくてもよい。

**1. 確かめる。** サイトがこの道具を通してくれるかを、最初に確かめる。

```
uv run tools/wiki-jp/crawl.py probe
```

3 行ほどが出る。`robots.txt: 200 ...` の行、`sitemap: 200, N entries, M mention dominiondeck` の行、`top page: 200, N in-wiki links` の行である。その下に、フォームかコメントらしい名前の要素が、`3 x <div class="..." id="...">` の形で並ぶ。本文は出ない。

- 3 行とも 200 なら、次へ進む。
- `STOPPED: ...` と出て終わったら、サイトに拒まれたか、様子がおかしい。**そこで終わりにする。** 理由を `sources/wiki-jp-crawl/stop.json` で読む。403 や確認画面なら、`clear-stop` で解除して試し直さない。サイトは、この道具を通さないと言っている。
- `sitemap: not listed ...` は、サイトマップを要求しなかったという意味で、異常ではない。
- 並んだ要素の名前に、保存したくない欄（コメント欄の仲間）が見えたら、手順 2 の前に `strip.json` を足す（後述）。

**2. 集める。** 時間帯が開くのを待って、動かす。

```
uv run tools/wiki-jp/crawl.py fetch --wait-for-window
```

端末は開いたままにする。マシンが眠ると、待ちも進みも止まる。時間帯の外なら、開くまで眠り、閉じる時に止まる。最後に `done: ...; saved N pages` と出る。`...` の部分で次の手が決まる。

- `the frontier is empty`: 辿るページがなくなった。終わりである。
- `--max-pages 1000 reached`、または `the time window closed`: 異常ではない。次の晩に、同じコマンドをもう一度実行する。保存済みのページは、二度と要求されない。
- `outside the time window; no request made`（`--wait-for-window` を付けなかった時）: 要求は出ていない。

`STOPPED: ...` と出て終わった時は、手順 1 と同じに読む。停止記録があるうちは、`fetch` も `probe` も、何も要求せずに終わる（終了コード 3）。

**3. 見る。**

```
uv run tools/wiki-jp/crawl.py status --sample 5
```

`index:` の行に、保存した数（`saved`）と、404 などの数が出る。`frontier:` の行は、これから辿るページの数である（robots.txt は、実行の最初に読むので、ここには反映されない）。`stop record:` の行が `none` なら、止まっていない。`--sample 5` で、保存したファイルの名前が 5 つ出る。

**4. 停止記録を消すのは、理由を読んでからだけにする。**

```
uv run tools/wiki-jp/crawl.py clear-stop --reason "読んだ内容と、続けてよいと判断した理由"
```

理由は `events.log` に残る。遅すぎる応答、一時的な 5xx など、こちらの事情で説明がつく時だけ使う。403、429、確認画面は、サイトの意思表示なので、解除せずにやめる。

## 保存先のファイル

| ファイル | 内容 |
| --- | --- |
| `index.jsonl` | 追記だけ。url、status、time、bytes（受け取った大きさ）、sha256（保存した本文）、file |
| `pages/<URL の sha1>.html.gz` | 取り除いた後のページ |
| `requests.log` | 要求ごとに 1 行。時刻、GET、URL、状態、ミリ秒、バイト数 |
| `events.log` | 停止と、`clear-stop` の理由 |
| `stop.json` | 停止記録。あるうちは動かない |
| `seeds.txt` | 任意。トップページに足して辿り始める、パスか URL を 1 行に 1 つ。`#` で始まる行は無視する |
| `strip.json` | 任意。保存前に取り除く要素を足す。`{"selectors": ["div.sidebar", "#ad"]}` の形で、`タグ`、`#id`、`.class`、`タグ.class`、`タグ#id` が使える |

## この手順の確かめ

手順 1 から 4 を、空の保存先から、偽のサーバーに対して通して走らせた（`test_the_steps_of_the_readme_from_an_empty_directory`）。時計は偽物なので、待ちは実時間では起きない。実際のサイトの応答は、誰も確かめていない。
