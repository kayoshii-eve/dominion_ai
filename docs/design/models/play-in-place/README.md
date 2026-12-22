# 別の札を置いたまま使う群のモデル

[docs/design/play-in-place.md](../../play-in-place.md) のモデルである。性質、範囲、変種の反例、エンジンとの対応はその文書にある。

- `PlayInPlace.tla`: 手順（PlusCal の再帰の手続き `Play`）、その TLA+ への翻訳（`BEGIN TRANSLATION` から `END TRANSLATION`）、性質 P1 から P10、歴史を除いた見方 `ProcView`。
- `MC.tla`: 各実行の値（手札、Supply、双子の組の場の札）と、Q-0019 の比べの `ReadsAtMostThreePlays`。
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
- 変種（`Error: Invariant ... is violated.` と反例が正しい。TLC は終了コード 12 を返す）: `LoopCommand.cfg`、`LoopMouse.cfg`（`PlaysEnd`）、`MovesInPlace.cfg`（`NotMovedWhenNotInPlay`）、`ThisIsHost.cfg`（`ThisIsThePlayedCard`）、`HostKept.cfg`、`HostStays.cfg`、`KeepsTransitive.cfg`、`DurWayStays.cfg`（`StaysAsTheSourcesSay`）、`ChargePile.cfg`（`PileChangesOnlyByGains`）、`EngineFilters.cfg`、`EngineInherit.cfg`、`RcOnHost.cfg`（`OfferedIsLegal`）、`OldEstate.cfg`、`OverlordBecomes.cfg`（`SameResultAnyHost`）、`CountOnce.cfg`（`EveryPlayCounted`）、`EstateAnyTurn.cfg`（`EstateOnlyInInheritorsTurn`）、`SkipAfterEmpty.cfg`（`ThroneRoomPlaysTwice`）。
- 小さい合格の実行（`No error has been found` が正しい）: `ThroneRoomElsewhere.cfg`（`StaysAsTheSourcesSay`）。手札の Throne Room、Band of Misfits、Duration で、Band of Misfits が Supply の Throne Room を選ぶ。`TRKeeps` が「使った Throne Room」でなく「場に Throne Room がある」で札を残す誤った形なら、この実行が `StaysAsTheSourcesSay` の破れで落ちる。数は設計の文書の「数」。
- Q-0019 の2つの答えの比べ: `MouseReadsA.cfg`（`No error has been found` が正しい）、`MouseReadsB.cfg`（`Invariant ReadsAtMostThreePlays is violated.` が正しい）。

どの「確かめた」も、各 `.cfg` の値（手札、山の枚数、`MaxDepth` など）の境界の中でのことである。

全部を順に動かし、各実行の出力を一時ディレクトリに残して、結果の行だけを出す:

    out="$(mktemp -d)"
    for c in *.cfg; do "$J" -XX:+UseParallelGC -cp "$T" tlc2.TLC -workers 4 -metadir "$out/states-${c%.cfg}" -noGenerateSpecTE -config "$c" MC.tla > "$out/${c%.cfg}.txt"; printf '%s: %s\n' "$c" "$(grep -E 'No error|is violated' "$out/${c%.cfg}.txt" | head -1)"; done

最も長いのは `Commands.cfg`（約 22 分）と `MouseWide.cfg`（約 21 分）である。数、時間、測り方は設計の文書の「数」にある。この2つの `VIEW ProcView` の実行（下）も同じ大きさの探索である。macOS の `mktemp -d` は利用者ごとの一時ディレクトリに作り、`$out` は残る。出力を見終えたら消す。

歴史（`log`、`open`）は手順が読まない記録なので、手順が届く状態は歴史を足す前と同じはずである。それを、歴史を除いた見方 `ProcView` で数えて確かめる。各本体と双子の組の `.cfg` に `VIEW ProcView` を足した一時の設定で動かし、「異なる状態」が設計の文書の「数」の表の「歴史を除いた異なる状態」の列と同じになることを見る:

    for c in Commands Inherit Mouse InheritWide MouseWide TwinEstate TwinOverlord TwinMouse; do { cat "$c.cfg"; echo "VIEW ProcView"; } > "$out/$c-view.cfg"; "$J" -XX:+UseParallelGC -cp "$T" tlc2.TLC -workers 4 -metadir "$out/states-$c-view" -noGenerateSpecTE -config "$out/$c-view.cfg" MC.tla > "$out/$c-view.txt"; printf '%s: %s\n' "$c" "$(grep 'distinct states found' "$out/$c-view.txt")"; done

入れ子の深さは、`MaxDepth` だけを替えた一時の設定で測る:

    for N in 4 5 6; do for c in Commands Inherit Mouse; do sed "s/MaxDepth = 8/MaxDepth = $N/" "$c.cfg" > "$out/$c-$N.cfg"; "$J" -XX:+UseParallelGC -cp "$T" tlc2.TLC -workers 4 -metadir "$out/states-$c-$N" -noGenerateSpecTE -config "$out/$c-$N.cfg" MC.tla > "$out/$c-$N.txt"; printf '%s %s: %s\n' "$c" "$N" "$(grep -E 'No error|is violated' "$out/$c-$N.txt" | head -1)"; done; done

構文だけを確かめる:

    "$J" -cp "$T" tla2sany.SANY MC.tla

## 手順を変える時

`PlayInPlace.tla` の PlusCal（`--algorithm` のコメントの中）を変えたら、翻訳し直してから TLC を動かす。翻訳はファイルの中の翻訳を置き換え、`PlayInPlace.old` を残すので、それは消す。

    "$J" -cp "$T" pcal.trans -nocfg PlayInPlace.tla && rm PlayInPlace.old

質問の答えを書いた場所は、Q-0019 が `WayLegal`（と、変種用の `WayOffered`）、Q-0020 が `TRKeeps` と P4 の歴史の側 `SourceStay` である。どれも `define` の中にある。
