# 1. 開発環境と Hello, world!

**この章の目標：** `.nk` を読み込む処理系を用意し、値の返却と標準出力の違いを理解する。

## 1.1 ツールを確認する

本書は Linux のシェルを使う。Natk の初期処理系は Rust で書かれているため、まず Rust と Cargo が必要になる。Wasm を直接調べる章では Wasmtime と wasm-tools を、HTML 本の生成には mdBook を使う。

```sh
rustc --version
cargo --version
wasmtime --version
wasm-tools --version
mdbook --version
```

実測環境は rustc 1.100.1、Wasmtime 49.0.0、wasm-tools 1.252.0、mdBook 0.5.3。Rust の導入は [公式のインストール方法](https://www.rust-lang.org/tools/install) を参照する。これらが必要な環境で初めて依存クレートを取得する場合はネットワークへの接続が必要になる。すでにキャッシュがある環境では `--offline --locked` を使用できる。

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

## 1.2 最初の関数

**実行例** `book/examples/return-value.nk`：

```nk
{{#include ../examples/return-value.nk}}
```

`fn` は関数、`main` は実行プログラムの入口、`-> u64` はその関数が符号なし64ビット整数を返すことを示す。`return` は値を返す。先ほどの `42` はランナーが返却値を表示した結果であり、プログラムが文字列を出力したわけではない。

## 1.3 本当の Hello, world!

**実行例** `examples/codes/hello-world.nk`：

```nk
{{#include ../../examples/codes/hello-world.nk}}
```

```sh
"$RUN" examples/codes/hello-world.nk
```

```text
Hello, world!
```

ここでは標準出力の利用権を `stdout()` で取得し、エラーなら `?` で返す。`write_all` に出力資源を渡し、`await` で書き込み操作を駆動する。処理系が裏で勝手に `println()` を実行しているわけではない。今は記法を暗記する必要はない。[Result](errors.md)、[非同期](async.md)、[入出力](io.md) の章で順に分解する。

## 1.4 パースと実行の違い

```sh
"$PARSE" book/examples/return-value.nk --ast
```

AST は構文を解釈した結果である。パース成功は型・所有権・最適化保証まで正しいという意味ではない。`run` はさらにコンパイルと実行を行う。

**演習 1：** `return-value.nk` を別のファイルにコピーし、`42` を `73` に変える。関数の戻り値と stdout の違いを説明する。
