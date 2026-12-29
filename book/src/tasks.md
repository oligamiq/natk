# 13. Task・Scope・停止と回収

非同期処理は単独の操作を待つだけでなく、別の実行単位を持つことがある。その所有者と寿命、誰が正常終了を確認するかまで決める必要がある。

## 13.1 操作・タスク・回収

**仕様**：spawn の結果である owned task handle は無視・上書き・暗黙 Drop できない。明示的な回収、停止後の回収、責任の適法な引継ぎなどが必要。停止要求を送ったという理由だけで責任が終わったと扱わない。独立 worker が動く場合でも、I/Oや外部メモリへのアクセス権を与えたとは限らない。

```text
scope A ── owns ── task handle
   │ destination B agrees (offer)
   │ accepted transfer → receipt
   └──────────────────── scope B claims receipt → owns task
                               ↓ prepare join → ticket
                               ↓ poll / terminal confirmation
                               ↓ take completion → resolved
```

## 13.2 現在実際に確認できるAPI

`library/std/task/test_scope.nk` は限定されているが、実際の登録された scope と有限 `TaskHandleU64` / `JoinTicketU64` を持つ型付きテスト provider である。引継ぎは `scope_accept` で offer を得てから `task_transfer` を行い、receipt を `scope_claim` する。Refused は元の Task と Offer の所有権を返し、予約の失効と発行済み Offer の処分を別々に扱う。

`task_prepare_join` は実際のハンドルから ticket を得る操作であり、`task_poll_join` は準備状態を観測、`task_take_join` が完了値を取り出す。未完・異なる scope といった拒否の経路でも実際の残余所有物を保持する。基準時点では、一般の任意個数のグループ、汎用 `TaskHandle<T>`、すべての production I/O runtime が完成しているわけではない。

CLI の `--codrive-test` は主に前章の固定二操作のための実験的経路で、この型付き全APIの実行器を一つのコマンドで利用できるとは限らない。まず Rust host 側の専用統合試験を使用する。

```sh
cargo test --offline --locked -p natk-core \
  --test codrive_typed_accountable_source \
  --test codrive_typed_accountable_parent_source
```

本書の基準実装で実行した結果は6件と4件、合計10件成功。引継ぎ後の Ready/Pending/cancel、取り違えた scope、未完 ticket の残余、失効した offer の処分、同じ Scope の protected グラフ、独立 worker の維持、所有権不正を拒否する検証が含まれる。ソースは `natk-core/tests/` で読める。これらは stage0 型付きソースと実ホスト実行のテストであり、全てが native bootstrap 側でも同じという主張ではない。R49d1 では普通の型付きscope native parityが検証済み、protected側のnative対応は本書の基準外。

## 13.3 deadline と Producer

**仕様**：timeout は「残余を返す」方針と「停止・回収を確認してから返る」方針を区別する。Producer は downstream が求めた要素の数と順序を守り、必要以上の I/O を勝手に開始しない。公平性について、同時完了時の選択の偏りを制御することと、CPUを占有する処理にも他のタスクの進行機会を与えることは別の問題である。現行 bounded deadline/fair fixture はあるが、一般の Producer API、worker 移送・共有メモリ並列のすべてを実装済みとは記さない。

**演習 13：** task transfer を拒否されたときに元 task、offer、receipt のどれが残るかを説明する。停止を要求したあと、なぜ poll と terminal take が必要になるかを考える。
