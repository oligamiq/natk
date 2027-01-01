# C. 実装対応表・出典・再現性

## 基準と読み替え

言語仕様 v0.1.39（`SPEC-ENTRY-039-001/002`、`.nk`、v0.1.37 `SPEC-OPT-037-001..004` を継承）、非同期 r1.24（B2、SW-CON-001..025 と採用済みの追加契約）。これらの文書には古い言語名・拡張子・実装状態についての歴史記録も含まれるため、現行 overlay を優先する。初版ホスト実行例は `10caf9b8e696acbdbd987cbdd03da8334e86e01b` を基準とする。2027年1月1日追補は `89ea1c0653f73d318ad58754727a9b6fd9ea19de` CLI で検査する。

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

## 2027年1月1日・2日の追補

| 項目 | 89ea1c0 から cea343d までの確認範囲 |
| --- | --- |
| 前半の通常記法 | 型指定、省略、制御構文、素数の篩、属性なしの構造体・列挙型 |
| エラー伝播 | 明示 match と ? の同じ結果 |
| メソッド | dot 呼出しと明示的な `Type::method(receiver, ...)` |
| 借用 | 型付き操作で loan/restore が残る |
| ID 領域 | 名前付き束縛、独立した入力省略、入力由来の出力関係の限定ソース検証。物理生成拒否 |
| 管理型の領域引数（案A1・A2） | `Store<'a>` と `List<'a>`、直接 ID・Option・タプルの入れ子フィールドを再帰的にソース検証。物理生成拒否 |
| 複合値の領域関係（案A3） | 普通の関数へ Option・タプル全体を渡し、戻り値まで個々の領域関係を検証。物理生成拒否 |
| 管理・生存・アクセス権 | 新規割当て、ID の生存、Token、物理 lowering は未実装。上の型表記自体は実行可能な管理ライブラリではない |
| 存在束縛による結果領域（E1） | `exists<'r> Arena<'r>` は戻り値専用の明示束縛。所有の生成・包装の根拠がなければ状態122で拒否。 |
| 正規の管理領域の所有関係（E2） | `alloc::typed::open` の `Memory` を直接の所有フィールドへ一度だけ移す限定ソース検証。状態119、物理生成は未実装。 |
| 所有資源の局所移動・再包装（E3a） | 正規生成関数の呼出し、変更不可の `let` による所有位置の移動、同じ領域を保った終端の再包装。状態119、一般の包装を開く規則と物理生成は未実装。 |
| 普通の関数での終端処理（E3b） | 単一の正規生成呼出しと名前移動、実際の Memory フィールドの close、Closing の網羅 match、Busy での所有資源の再試行への移動を検証。状態119、所有資源の破棄などは122。一般的な包装の開封・ID 生存・物理生成は未実装。 |
| 管理オブジェクトの線形移動（E3c） | 同一型・領域の一入力一出力を持つ正確な関数に、既存の所有資源を名前移動で受け渡す。元の所有者は移動済み、戻り値は同じ領域と既存の資源の証明を保持。状態119、移動済み所有者の再利用などは122。物理生成拒否。 |
| 条件付き終端処理の委譲（E3d） | 実際の所有資源の根拠を持つ呼出し側が同じ管理型の終端処理関数へ資源を一度だけ渡し、正規 close と網羅 match、Busy での所有資源の処理を検証してスカラーを返す。状態119、未証明の呼出し・再利用などは122。一般の物理生成は拒否。 |

```sh
book/tools/check-current-examples.sh natk
```

## Core Debug の明示ホスト資源

Native 実装（`7f6f79e`）は通常の同期 Core Wasm の Debug でも、明示 Input と有限の word-Storage、および両方を組み合わせる操作（Block の truncate を含む）に対応する。Release と同じ所有・予算の検査とホスト ABI を保持し、Debug では省略可能な算術最適化と Flavor による再利用を無効にし、ホスト操作を純粋計算とはみなさない。この対応は成果物・診断の発行用ホスト機構、一般の非同期・WASI・Web の対応拡張や、公開 Area・Slab API の実装を意味しない。本書のブラウザ実行例は引き続き Release を使用する。

## トレイト追補

具体型の静的なトレイト実装と `Type::member(value)` を Rust 実装と Native の双方で検証する（Native T1 基準 `a16b78b`）。不足・重複・型の不一致・同名候補の曖昧さは拒否する。モジュールをまたぐ契約は名前の文字列だけでなく宣言の同一性で照合する。第5章の例では実行時ディスパッチを用いない。通常関数の型引数ごとの単一インライン境界 `T: Value` は Native T2 と Rust 側で対応し、具体型の正確な実装を確認して静的に特殊化する。構造的に同名の関数を持つだけの型は拒否する。通常の同期関数の有限 `where` 節（T3a）は Rust 実装と Native の双方で対応し、同じインライン境界と同一の静的契約を確認する。異なる型引数ごとに一つの境界をコンマで列挙できるが、末尾コンマ・重複・未宣言・未証明の境界は拒否する。一般的な複合境界・型定義への境界・動的ディスパッチは本教材に含めない。

関連型契約（T3b-I）は Rust 実装（`3242594`）と Native 実装（`26a29a1`）の双方で対応する。トレイトに `type Item;` を宣言し、契約の関数シグネチャで `Self::Item` を参照し、具体型への実装に `type Item = u64;` と対応する具体的な関数シグネチャを記述できる。Native の通常 Core Wasm では Debug・Release の双方でスカラー、タプル、別モジュールの非Copy型を含む有限例の実行を確認した。関連型の定義漏れ、重複、同一性や型の不一致は拒否する。Native T3b-I の段階では一般の `T::Item` 射影、GAT（型引数を持つ関連型）、関連型の定義における型引数付きの型や、射影を含む型引数の適用は未実装であり、参照・`frozen` の関連型についてはメソッドを持たないトレイトでの契約検証を確認した。参照・`frozen` を用いる実行時の対応拡張を意味しない。

T3b-II は Rust 実装（`245c105`）に続き、Native 実装（`091d4f5`）でも、明示的なトレイト境界を持つ通常の同期ジェネリック関数の引数・戻り値の型に `T::Item` を記述できる。境界と具体型への実装を正確に照合し、具体型が確定した時に関連型を解決する。有効な未使用関数のシグネチャも宣言された境界・関連型との対応を検査し、特殊化は実際に必要になった時に行う。Native ではスカラー、非ジェネリックの具体名付き型（非Copy型と `Self` を含む）、unit を関連型の定義に使え、シグネチャのタプル中にこれらの射影を含める有限例を確認した。Debug・Release それぞれ9例の実行を検証し、誤った型・実装・所有権や未対応の型位置は成果物を生成せず拒否する。

関連型の定義における複合型・型引数付きの型、型引数内の射影、参照や `frozen` の実行時射影、GAT、および関数本体や一般の型位置での射影は、今回の Native 対応に含まれない。全ての Rust 側機能との同等性を意味しない。第5章の実行教材では同じジェネリック関数を二つの具体型に特殊化して、異なる戻り値の型を利用する。

## 静的 panic の実装範囲

Rust 実装では、静的テンプレートの字句・構文、局所変数のキャプチャと型、終端フローをソース段階で検証する。`natk check` の source-only 成功は実行用成果物の証明ではなく、`natk build` はまだ拒否する。Native N1（`9fb104e`）では `panic` 文とテンプレート構文を解析し、構文上妥当な文は報告・lowering 未確立のゲート910、不正な構文は112で拒否する。どちらも実行用 Wasm は生成しない。Native N1 はキャプチャの型・所有権を検証し終えたという意味ではない。ブラウザで実行中に生じる既存の overflow／bounds 診断と、利用者が記述する `panic` の未実装の実行時報告は別の仕組みである。本書の実行教材にはまだ `panic` の例を含めない。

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

下記の旧初版再現手順で build を済ませ、次のコマンドを実行する。

```sh
book/tools/check-examples.sh "$RUN"
mdbook build book
```

`check-examples.sh` は source-level の正常結果・意図した失敗、標準 WASI 出力、明示ファイルの作成と既存物保持、固定二操作の実 wake と最適化の証拠を確認する。教材内の全演習の変更を網羅するわけではない。`cargo test` の typed scope 統合試験は [第13章](tasks.md) を参照。

再現用スクリプトの既定は固定 compiler baseline、書籍は実行元のコミット済み `book/` を独立して重ねる。別の compiler ref への明示 override は `SNAPSHOT.txt` の SHA と、その版で行った検証結果を併記して扱う。Git に追跡された workspace の不足を補う教材用 member は、独立コピーのみに存在する。検証のための補助であり、正式 Natk CLI、パッケージマネージャ、配布パッケージではない。Book の作成にあたりコンパイラのトラッキング対象コードは変更していない。

## 旧初版の詳細な実行例を再現する

後半には初版の低レベルホスト実行を再現する例もある。そこで使う `$RUN` と `$PARSE` は以下の旧例示ランナーを指し、現在の CLI とは別の入口・オプションを持つ。第1〜5章だけを試すならこの補足は不要。

### 追跡済みチェックアウトに関する注意

この基準コミットのルート `Cargo.toml` は `natk/` と `natk-core/` を workspace member としているが、Git で追跡されているのは後者だけである。未追跡の CLI scaffold がない clean checkout では、そのまま Cargo コマンドを実行すると `failed to load manifest for workspace member .../natk` になる。この状態を正式な CLI 配布とみなしてはいけない。

本書の実測を再現するには、既存 checkout の現在の HEAD に依存せず、補助スクリプトで **新しく作成する教材専用ディレクトリ**を用意する。既定では処理系を `10caf9b8e696acbdbd987cbdd03da8334e86e01b` に固定し、実行元 checkout のコミット済み `book/` だけを別に重ねる。元の checkout・作業途中のファイル・未追跡の `natk/` は変更・コピーしない。欠けている member を満たす仮 manifest と空の Rust main はコピーのみに作成する。正式 Natk CLI や言語機能を提供しない。実際の2つのコミットとモードは `SNAPSHOT.txt` に記録される。

```sh
# 本書を含む Natk checkout のルートで実行する。
# 必ずまだ存在しないディレクトリ名を指定する。
book/tools/prepare-demo-workspace.sh "$HOME/natk-tutorial-demo"
cd "$HOME/natk-tutorial-demo/source"
export CARGO_TARGET_DIR="$HOME/natk-tutorial-demo/target"
# 初回、キャッシュがない場合だけ（依存を取得する）。
# cargo fetch --locked
cargo build --offline --locked -p natk-core --example run --example parse
```

別の処理系版（例えば現在の `main`）で確認したい場合は、まだ存在しない別名のディレクトリを指定して実行する。

```sh
# 実行元 checkout に存在するローカル Git ref、完全なコミットSHA等を指定する。
book/tools/prepare-demo-workspace.sh --compiler-ref main "$HOME/natk-tutorial-main-demo"
cd "$HOME/natk-tutorial-main-demo/source"
export CARGO_TARGET_DIR="$HOME/natk-tutorial-main-demo/target"
cargo build --offline --locked -p natk-core --example run --example parse
book/tools/check-examples.sh "$CARGO_TARGET_DIR/debug/examples/run"
```

これは明示的に別版を検証するためのモードであり、本書の既定基準での結果がそのまま適用されるものではない。`SNAPSHOT.txt` の具体的な compiler SHA と、その版で実際に行った試験の結果を照合する。元の checkout が古い基準コミットを持たない場合は Git 履歴を正規の手段で取得してから実行する。書籍の HTML だけを含む ZIP はコンパイラを含まないため、プログラムを実行するには Git checkout が必要である。

以降は選んだソースコピーのルートでコマンドを実行する。基準以外を選んだ場合はその版の検証結果に従う。例示ランナーは次のように呼ぶ（独立 target を指定していない場合は `target`）。

```sh
export RUN="${CARGO_TARGET_DIR:-target}/debug/examples/run"
export PARSE="${CARGO_TARGET_DIR:-target}/debug/examples/parse"
"$RUN" book/examples/return-value.nk
```

出力は `42`。このコマンドで使うのは追跡済みの `natk-core/examples/run.rs` であり、インストール済みの `natk` コマンド、パッケージマネージャ、REPL を仮定していない。
