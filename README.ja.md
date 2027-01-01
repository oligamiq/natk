# Natk

[English](README.md)

Natk は、計算・所有権・メモリ・外部資源の明示を重視する実験的なプログラミング言語と WebAssembly コンパイラである。型付き状態遷移を設計の基礎に据え、要求された最適化が実際の生成物で満たされていることを検証する。すべてのプログラムに特定のメモリ表現を要求することなく、コストの高い処理や資源の利用を明確にすることを目指している。

言語とツールチェーンは開発中である。実装済みのソース意味論、検証済みの最適化特性、今後実装する機能は区別して扱う。

## 学習と体験

- [Natk Tutorial Book（日本語）](https://natk-book.pages.dev/) ·
  [GitHub Pages ミラー](https://oligamiq.github.io/natk/)
- [Natk Playground](https://natk-playground.pages.dev/)
- [GitHub Releases](https://github.com/oligamiq/natk/releases) ·
  [ビルド・検証 CI](https://github.com/oligamiq/natk/actions/workflows/peripheral-tools.yml)

チュートリアルは一般的な記法から始まり、後半で Natk 固有の所有権・資源管理・糖衣構文を扱う。対応する完全なコード例はブラウザ内で実行・編集・リセットでき、診断例も実際のコンパイラで検査する。ブラウザの実行環境は資源制限付きの純粋な Core Wasm であり、一般的な WASI ホストではない。

チュートリアルの公開ミラー2か所と独立した Playground は、main の検証済みビルドから自動更新される。Playground の配備は CI で独立して設定・有効化されている。

## インストール

### ビルド済みバイナリ

[Releases](https://github.com/oligamiq/natk/releases) から、利用するコミットに対応する `tooling-...` プレリリースをダウンロードする。

| プラットフォーム | アーカイブ名の接頭辞 |
| --- | --- |
| Linux x86-64 | `natk-tools-x86_64-unknown-linux-gnu-` |
| Windows x86-64 | `natk-tools-x86_64-pc-windows-msvc-` |

ZIP と対応する `.sha256` ファイルを選び、SHA-256 チェックサムを照合する。アーカイブを展開し、`natk` と `natk-lsp`（Windows では `.exe` ファイル）に PATH を通す。リリースにはソースの正確なリビジョンを示すマニフェストが含まれる。

### ソースからビルド

Rust と Cargo をインストールした環境で、Git に追跡されている独立したパッケージマニフェストを使用する。

```sh
git clone https://github.com/oligamiq/natk.git
cd natk
cargo install --locked --path natk-cli
cargo install --locked --path tooling/natk-lsp
natk --version
```

これらのパッケージには、ルートワークスペースが参照するローカル専用の `natk/` scaffold は必要ない。開発用の完全なビルドおよびテスト手順は [CI とリリース](ci/README.md) を参照。

## 最初のプログラム

以下を `main.nk` として保存する。

```rust
fn main() -> u64 {
    return 42;
}
```

```sh
natk run main.nk
# 42
```

これは検証済みの [return-value の例](book/examples/return-value.nk) と同一のソースである。既定の `core-memoryless` ターゲットではコンパイラの Core Wasm ランナーがスカラー値を表示する。I/O を使うプログラムは自身の出力を行う。

## コマンドライン

```sh
natk check main.nk             # Check without writing or running an artifact
natk run main.nk               # Compile and execute
natk build main.nk             # Produce main.wasm
natk build main.nk --debug     # Produce main.debug.wasm
natk verify main.nk            # Validate the artifact and optimization evidence
natk expand main.nk --wat      # Inspect the actual emitted Wasm text
natk fmt main.nk --check       # Check formatting without modifying the file
```

`natk new my-project` でローカルプロジェクトを作成できる。既存ディレクトリで初期化するには `natk init` を使う。ローカルプロジェクトは `natk.toml` と `src/main.nk` を使用する。パッケージレジストリおよび自動依存関係解決は未実装である。

コンパイラのオプション、明示的なモジュール、資源へのアクセス許可、診断については [CLI リファレンス](natk-cli/README.md) と `natk <command> --help` を参照。

## ターゲットとコンパイラの実装状況

| 出力ターゲット | 現在の対応範囲 |
| --- | --- |
| `core-memoryless` | 検証済みの Core Wasm の部分集合。暗黙のゲスト線形メモリなし |
| `wasi-p1` | 対応する WASI Preview 1 のコマンド形式 |
| `wasi-p2` | 対応する WASI Preview 2 のコマンド形式 |
| `wasi-p3` | 対応する WASI Preview 3 のコマンド形式 |

WASI の実行には対応する Wasmtime のインストールが必要である。ターゲットを暗黙に別のものへ置き換えることはない。ゲストのファイルシステムやその他の対応する外部資源には明示的なアクセス許可が必要となる。[ターゲットの例](examples/targets/README.md) および [CLI のターゲット文書](natk-cli/README.md) を参照。

Natk は生成するプログラムに対して release と debug の出力プロファイルを持つ。Rust 製コンパイラ自体の Cargo ビルドモードとは独立しており、debug でも要求された最適化の検証は省略されない。必須特性、期待特性、実際の最終生成物に基づく証拠の違いは [最適化の章](book/src/optimization.md) を参照。

コンパイラは段階的に拡張される検証済みの部分集合を実装しており、すべてのソース記法がすべてのターゲットで動作するわけではない。特に、管理領域付きシグネチャと所有関係をソース上で検証できても、物理アロケータや実行時の ID 格納が実装されていることを意味しない。ブラウザランナーは純粋な Core に限定され、未対応のソース形式・バックエンド機能は明示的に拒否する。詳細は [実装状況](book/src/status.md) と [コンパイラの開発記録](natk-core/README.md) を参照。

## コンパイラの実装

- Rust 製のブートストラップコンパイラ（`natk-core` と `natk-cli`）は、開発用フロントエンド、意味論の検査、ターゲットへの lowering を提供する。
- Natk 製コンパイラ（`bootstrap/`）は、対応するブートストラッププロトコルを用いて自身をコンパイルできる。CI は連続する3世代のコンパイラがバイト単位で一致すること、Wasm が有効であること、実際のサンプル出力が正しいことを確認してからブラウザ用成果物を作成する。
- コンパイラ自体のビルド構成は、アプリケーションの出力ターゲットや debug/release プロファイルとは別である。`tools/` の限定的なブートストラップ用ビルドブリッジは、full/browser コンパイラプロファイルと明示的な WASI 機能の選択に対応する。[構成設計と検証済みの実行手順](docs/superpowers/specs/2027-01-02-compiler-build-composition.md) を参照。これは汎用的な言語レベルのコンパイル時機能選択システムではない。 現在のソースは `natk compiler build` を提供する。必要な信頼済みチェックアウトと検証済みコンパイラコマンド、機能・プロファイルの選択オプションについては [CLI リファレンス](natk-cli/README.md) を参照。

## エディタ対応

独立した `natk-lsp` は、コンパイラと同じ Rust 製フロントエンドを共有する。[Zed 拡張機能](editors/zed/README.md) は言語登録、Tree-sitter によるハイライト、LSP 連携を提供する。リリース版拡張機能とネイティブ LSP バイナリを、それぞれ GUI とプロジェクトを実行する適切なマシンへインストールする。

診断、補完、ナビゲーション、フォーマット機能と現在の対応範囲・制約については [言語ツール](tooling/README.md) を参照。

## リポジトリ構成

| ディレクトリ | 内容 |
| --- | --- |
| [`natk-core/`](natk-core/) | Rust 製フロントエンド、コンパイラ、ランナー、テスト |
| [`natk-cli/`](natk-cli/) | 独立した CLI |
| [`bootstrap/`](bootstrap/) | Natk 製コンパイラ |
| [`library/`](library/) | 標準・コア・割当てライブラリのソース |
| [`runtime/`](runtime/) | 明示的なネイティブコンパイラ／backing アダプタ |
| [`tooling/`](tooling/) | 解析、LSP、コンパイラのパッケージ化 |
| [`editors/zed/`](editors/zed/) | Zed 拡張機能と文法 |
| [`examples/`](examples/) | 言語とターゲットの使用例 |
| [`playground/`](playground/) | ブラウザコンパイラ環境 |
| [`book/`](book/) | チュートリアルのソース、例、ブラウザランナー |
| [`tools/`](tools/) · [`ci/`](ci/) | ブートストラップ、ビルド構成、リリース検証 |

## 開発・検証

```sh
cargo test --locked --manifest-path natk-cli/Cargo.toml
cargo test --locked --manifest-path tooling/Cargo.toml
book/tools/check-current-examples.sh natk
mdbook build book
python3 ci/test-book-deploy.py
```

CLI と言語ツールのテストコマンドは、それぞれ Git に追跡された独立ワークスペースを使用する。`mdbook build` は文書のプレビューを生成する。公開版チュートリアルの対話的なコンパイラを再現するには、検証済みブラウザパッケージが必要である。

ネイティブコンパイラの完全な固定点検証、ブラウザおよびリリース検証については [CI とリリース](ci/README.md) を参照。チュートリアルの例の検証方法と過去の版の基準は [チュートリアル開発ガイド](book/README.md) に記載している。

意味論やコード生成を変更する際は、成功例・失敗例の両方のソーステストを追加し、生成物も検証する。ソース上のアサーションだけで、実際の生成物が満たしていない特性の証明ができたと扱わないこと。
