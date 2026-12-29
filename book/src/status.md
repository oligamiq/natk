# C. 実装対応表・出典・再現性

## 基準と読み替え

言語仕様 v0.1.39（`SPEC-ENTRY-039-001/002`、`.nk`、v0.1.37 `SPEC-OPT-037-001..004` を継承）、非同期 r1.24（B2、SW-CON-001..025 と採用済みの追加契約）。これらの文書には古い言語名・拡張子・実装状態についての歴史記録も含まれるため、現行 overlay を優先する。本書は `10caf9b8e696acbdbd987cbdd03da8334e86e01b` の実装を基準とする。

| 項目 | この基準の実装・検証範囲 |
| --- | --- |
| `.nk`, `fn main`, `return` | tracked Stage0 parser/run、純粋 Core Wasm の通常入口。 |
| `u64`, `bool`, `str16` | 有限例、型・境界検証。全数値型・一般動的文字列未完。 |
| 関数、分岐、ループ、積型・和型 | 現行の有限構文と型・所有権チェック。 |
| nominal Result、`?` | 有限結果型の残余伝播。一般的ジェネリクス・型変換のすべては未完。 |
| nonCopy と借用 | 限定型、所有者の移動・戻し・借用・MustSettle。一般所有権・すべての型形状は未完。 |
| メモリ管理 | 有限の明示ホスト provider/block と予算、guest memoryless。一般 B2 InitSlot/Area/Outstate は未実装／API未確定。 |
| モジュール・標準ライブラリ | `--module`, ordinary `use`, `pub`、低レベル明示 host binding。パッケージ管理なし。 |
| async | Ready/Pending、有限継続グラフ・select2・fair/deadline等の bounded test profiles。 |
| scope / task | typed ordinary/protected Stage0 テスト、native ordinary R49d1。一般的な任意グループ／generic `TaskHandle<T>`、全production runtime は別。 |
| 最適化 | 対応済み property・ターゲットと実測証拠。Unknown の hard requirement は失敗。全仕様完了ではない。 |
| 標準入出力・ファイル | Core、WASI P1/P2/P3 の現在の有限例でバイト一致。汎用ネットワーク・多操作production ABI未完。 |
| self-hosting | 実装された Core bootstrap subset の固定点、独立実例・誤例を確認した開発記録。万能コンパイラの完成ではない。 |

## 参考資料

本書の教育構成は Rust 公式 book を参照したもの。個々の Natk 記法とコードの意味は Rust を直接置き換えて得たものではない。説明文は独自に記述した。

- [The Rust Programming Language](https://doc.rust-lang.org/book/)：導入・章立て・反復学習の構成。Steve Klabnik、Carol Nichols、Chris Krycho、Rust Community。
- [Rust Book: Hello, World!](https://doc.rust-lang.org/book/ch01-02-hello-world.html)：導入でコンパイル・実行・関数の説明を順に行う構成。
- [Rust Book: Understanding Ownership](https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html)：所有権を独立した学習単位にする構成。
- [Rust Book: Fundamentals of Asynchronous Programming](https://doc.rust-lang.org/book/ch17-00-async-await.html)：非同期／並行／並列の区別と応用へ進む構成。
- [WASI snapshot-01](https://github.com/WebAssembly/WASI/tree/snapshot-01/phases/snapshot/witx)：P1 ABI。
- [WASI 0.3.0 stdio](https://github.com/WebAssembly/WASI/blob/v0.3.0/proposals/cli/wit/stdio.wit)、[run](https://github.com/WebAssembly/WASI/blob/v0.3.0/proposals/cli/wit/run.wit)：P3 interface。

Natk の技術的根拠は対象コミットの `natk-core/README.md`、`library/`、`runtime/`、`examples/codes/`、`natk-core/tests/`、`tools/verify_bootstrap.sh` と当該現行仕様。旧 README の「まだ未実装」の記載は後続節で更新され得る。表は本書の基準コミットに限る。

## 教材を再検証する

ルートで [第1章](getting-started.md) の build を済ませ、次のコマンドを実行する。

```sh
book/tools/check-examples.sh "$RUN"
mdbook build book
```

`check-examples.sh` は source-level の正常結果・意図した失敗、標準 WASI 出力、明示ファイルの作成と既存物保持、固定二操作の実 wake と最適化の証拠を確認する。教材内の全演習の変更を網羅するわけではない。`cargo test` の typed scope 統合試験は [第13章](tasks.md) を参照。

再現用スクリプトの既定は固定 compiler baseline、書籍は実行元のコミット済み `book/` を独立して重ねる。別の compiler ref への明示 override は `SNAPSHOT.txt` の SHA と、その版で行った検証結果を併記して扱う。Git に追跡された workspace の不足を補う教材用 member は、独立コピーのみに存在する。検証のための補助であり、正式 Natk CLI、パッケージマネージャ、配布パッケージではない。Book の作成にあたりコンパイラのトラッキング対象コードは変更していない。
