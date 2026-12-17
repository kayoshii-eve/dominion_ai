# 別の札を置いたまま使う群のモデル

[docs/design/play-in-place.md](../../play-in-place.md) のモデルである。性質、範囲、変種の反例、エンジンとの対応はその文書にある。

- `PlayInPlace.tla`: 手順（PlusCal の再帰の手続き `Play`）、その TLA+ への翻訳（`BEGIN TRANSLATION` から `END TRANSLATION`）、性質。
- `MC.tla`: 各実行の値（手札、Supply、双子の組の場の札）。
- `*.cfg`: 実行ごとの設定。1行目のコメントが何の実行かを言う。本体と双子の組は性質を全部確かめ、変種は狙った性質だけを確かめる。

## 道具

TLC は統括が入れた tla2tools v1.8.0 の jar と、その JDK 21 を使う（`.orchestrate/tools/README.md`。リポジトリの外、git が無視する）。この機械のふつうの Java は 1.8 で、TLC は動かない。`ROOT` は `.orchestrate/` のある主のチェックアウトの場所である。

    ROOT=<主のチェックアウトの絶対パス>
    J="$ROOT/.orchestrate/tools/jdk/jdk-21.0.13.1+2/Contents/Home/bin/java"
    T="$ROOT/.orchestrate/tools/tla/tla2tools.jar"

## コマンド

このディレクトリで動かす。TLC の作業ファイル（`states/`）は一時ディレクトリに置き、反例の TLA+ ファイルは書かせない。

    cd docs/design/models/play-in-place
    "$J" -XX:+UseParallelGC -cp "$T" tlc2.TLC -workers 4 -metadir "$(mktemp -d)" -noGenerateSpecTE -config Commands.cfg MC.tla

`Commands.cfg` を次のどれかに替える。

- 本体（`Model checking completed. No error has been found.` が正しい）: `Commands.cfg`、`Inherit.cfg`、`Mouse.cfg`。広げた組の `InheritWide.cfg`、`MouseWide.cfg` も同じ。
- 双子の組（同じ）: `TwinEstate.cfg`、`TwinOverlord.cfg`、`TwinMouse.cfg`。
- 変種（`Error: Invariant ... is violated.` と反例が正しい。TLC は終了コード 12 を返す）: `LoopCommand.cfg`、`LoopMouse.cfg`（`PlaysEnd`）、`MovesInPlace.cfg`（`NotMovedWhenNotInPlay`）、`ThisIsHost.cfg`（`ThisIsThePlayedCard`）、`HostNotKept.cfg`（`StaysAsTheSourcesSay`）、`ChargePile.cfg`（`PileChangesOnlyByGains`）、`EngineFilters.cfg`、`EngineInherit.cfg`、`RcOnHost.cfg`（`OfferedIsLegal`）、`OldEstate.cfg`、`OverlordBecomes.cfg`（`SameResultAnyHost`）。

全部を順に動かし、各実行の出力を一時ディレクトリに残して、結果の行だけを出す:

    out="$(mktemp -d)"
    for c in *.cfg; do "$J" -XX:+UseParallelGC -cp "$T" tlc2.TLC -workers 4 -metadir "$out/states-${c%.cfg}" -noGenerateSpecTE -config "$c" MC.tla > "$out/${c%.cfg}.txt"; printf '%s: %s\n' "$c" "$(grep -E 'No error|is violated' "$out/${c%.cfg}.txt" | head -1)"; done

最も長いのは `Commands.cfg` で、この機械で 2 分ほどかかる（数と測り方は設計の文書の「数」）。

構文だけを確かめる:

    "$J" -cp "$T" tla2sany.SANY MC.tla

## 手順を変える時

`PlayInPlace.tla` の PlusCal（`--algorithm` のコメントの中）を変えたら、翻訳し直してから TLC を動かす。翻訳はファイルの中の翻訳を置き換え、`PlayInPlace.old` を残すので、それは消す。

    "$J" -cp "$T" pcal.trans -nocfg PlayInPlace.tla && rm PlayInPlace.old

未決の質問の答えで仮定を変える場所は1か所ずつである。Q-0019 は `WayLegal`（と、変種用の `WayOffered`）、Q-0020 は `TRKeeps`。どちらも `define` の中にある。
