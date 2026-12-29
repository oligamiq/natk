# B. 用語集

| 用語 | 意味 |
| --- | --- |
| Artifact | 選択されたターゲットへの最終生成物。Wasm等。 |
| Copy / nonCopy | 値の複製が許されるか、所有権の一意性を守って移動が必要か。 |
| Borrow | owner を保持したまま許可された読み取り・可変アクセスを期限内で貸すこと。 |
| Cold | まだ駆動されず、処理や外部効果が開始されていない状態。 |
| Ready | 操作の結果が受け取れる状態。 |
| Pending / Parked | 未完の操作が状態と interest を保ち、再駆動を待つ状態。 |
| Runnable | 現在、駆動して進行させることが許された操作。 |
| Interest | どの外部条件の変化を待つかを示す登録対象。 |
| No-lost-wake | 準備確認／待機登録／通知の競合で必要な起床通知を失わない契約。 |
| Residual | エラーや選択後に残る owned value、未解決操作ないし責任。 |
| MustSettle | 未完の資源や操作の責任を放棄できず、明示的に回収または移譲する義務。 |
| Lease | 外部 I/O などが一時的に buffer や資源にアクセスする権限。 |
| TaskHandle / JoinTicket | 実行単位の責任を持つ handle、回収に向けて用意した ticket。一般型の実装は限定的。 |
| Scope | 実行単位とその責任の所属・寿命・回収を管理する範囲。 |
| Provider / Arena | 明示的に利用する資源供給者や領域。教材では有限の host word-block 予算として登場。 |
| InitSlot / Outstate | 採用済みの初期化途中所有物、非同期状態の外に置くペイロードの設計概念。一般APIは未確定。 |
| Guest memoryless | 生成ゲストのLinear Memoryなどを使用しない厳格なターゲットプロファイル。ホストやエンジン内部までメモリを使わないとは意味しない。 |
| WASI | WebAssembly System Interface。標準の外部機能用のABI／interface。 |
| Hard requirement | 指定した最適化条件を証明できないならコンパイルを失敗させる注釈。 |
| Advisory expectation | 指定条件の未達・未知を報告する非致命的注釈。 |
| Fixed point | コンパイラが同じコンパイラソースを再コンパイルしたとき、生成物が一致すること。この版では特定の自己ホスト subset について確認。 |
