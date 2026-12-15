# 既存のエンジンを流用せず、新しく作る

2026-12 の調査（[docs/research/existing-engines.md](../research/existing-engines.md)）では、step 型の API、状態の複製、隠れ情報の扱い、全拡張の網羅をすべて満たす既存のエンジンは見つからなかった。

網羅の広いエンジン（Geronimoo DominionSim、pydominion、Dominulator）は、どれも選択をコールバックで受け取る作りだ。これを step 型に変えて複製できるようにするのは、ほぼ書き直しになる。step 型で複製もできるのは JCA374/dominion-engine だけだが、基本セットの26枚しか扱っておらず、ライセンスもない。

既存のエンジンは、カードの挙動を確かめる参考と、後で固定戦略の対戦相手を作る時の参考にだけ使う。ライセンスのないコードは読むだけにして、写さない。
