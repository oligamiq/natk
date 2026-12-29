# Natk Tutorial Book（日本語・初版）

現行仕様 v0.1.39 / async r1.24 と、実装基準 `10caf9b8e696acbdbd987cbdd03da8334e86e01b` の区別を保った学習用文書です。Rust Book の段階的な学習構成を参考にした独自の教程であり、公式言語仕様の代替ではありません。

```sh
mdbook build book
mdbook serve book
```

HTML は `target/tutorial-book/` に生成されます。ソースは `src/`、実行・エラー教材は `examples/`。本書の読み始めは [序章](src/introduction.md) です。

追跡済みの `natk-core` の例示ランナーを使います。基準コミットには workspace member `natk/` が追跡されていないため、まっさらな clone からは [第1章](src/getting-started.md) の明示的な教材用独立コピーを使用してください。正式CLIをインストールするスクリプトではありません。

`tools/check-examples.sh` は `run` 実行ファイルを指定して、教材と既存の代表例・期待エラー・標準 WASI の出力を検証します。`wasm-tools` と `wasmtime` が必要です。本書の説明する範囲外の実装を保証するものではありません。
