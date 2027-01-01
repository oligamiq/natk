# Natk Tutorial Book（日本語・段階的入門）

入門章は一般的な記法で学び、後半で省略形と実際の意味、管理領域・所有権を説明します。入門と領域追補の基準は `89ea1c0`（A1〜A3：管理型の領域引数、入れ子フィールド、複合値の関数入出力までのソース検証。物理生成は拒否）です。E1 の存在束縛、E2 の正規管理資源の所有関係、E3a の局所移動・再包装、E3b の普通の関数での限定的な終端処理、E3c の同じ領域を保った線形所有資源の移動、E3d の条件付き終端処理の委譲までを追補します（E3d のコンパイラ基準 `cea343d`）。公開アロケータ、一般の包装を開く規則、実行時の格納は未実装です。

```sh
natk run book/examples/return-value.nk
book/tools/check-current-examples.sh natk
mdbook build book
```

旧初版の現行仕様 v0.1.39 / async r1.24 と、実装基準 `10caf9b8e696acbdbd987cbdd03da8334e86e01b` の区別を保った学習用文書です。Rust Book の段階的な学習構成を参考にした独自の教程であり、公式言語仕様の代替ではありません。

```sh
# 本書の実測と掲載用既存サンプルを固定して再現する。
book/tools/prepare-demo-workspace.sh "$HOME/natk-tutorial-demo"
cd "$HOME/natk-tutorial-demo/source"
mdbook build book
mdbook serve book
```

HTML はこのソースコピーの `target/tutorial-book/` に生成されます。元 checkout の `mdbook build book` はプレビューにも使えますが、参照する既存例はその checkout の版なので、掲載例の再現には上記を用います。ソースは `src/`、実行・エラー教材は `examples/`。本書の読み始めは [序章](src/introduction.md) です。

追跡済みの `natk-core` の例示ランナーを使います。基準コミットには workspace member `natk/` が追跡されていないため、まっさらな clone からは [付録C](src/status.md#旧初版の詳細な実行例を再現する) の明示的な教材用独立コピーを使用してください。正式CLIをインストールするスクリプトではありません。

`tools/check-examples.sh` は `run` 実行ファイルを指定して、教材と既存の代表例・期待エラー・標準 WASI の出力を検証します。`wasm-tools` と `wasmtime` が必要です。本書の説明する範囲外の実装を保証するものではありません。

[Peripheral tool CI](../ci/README.md) は main の関連変更に対し、現行コミットの独立コピーで教材実行試験と mdBook HTML 生成を行い、コミットSHA付きの成果物を公開します。HTML の `CI-SNAPSHOT.txt` は実際に検証したソースの版を示します。以下の初版固定基準を置き換えたという意味ではありません。

補助スクリプトの既定は固定 compiler baseline `10caf9b8e696acbdbd987cbdd03da8334e86e01b` であり、コミット済み `book/` は実行元 checkout の HEAD から独立して重ねます。`SNAPSHOT.txt` に解決した両 SHA を記録します。`--compiler-ref main NEW_DIRECTORY` 等は別の処理系版を選ぶ明示的 override です。その版に本書の基準検証結果を流用せず、ビルドと試験をその版で実施してください。

公開版の直接編集できるコード例・実行・リセットは、CI が同一リビジョンから検証・生成した Playground のコンパイラ資産を `natk-runner/` に含めて提供します。`mdbook build book` 単体は文書のプレビューで、実行エンジンを含みません。ブラウザで実行できる例とCLIの期待値は `examples/runnable.tsv` で管理し、実際のコード・モジュールと返り値を検証します。`examples/diagnostics.tsv` は完全な診断例と実測の Native 診断コード／実行時エラーを管理します。すべての実行対象例で「実行」は同じコンパイル・実行処理を行い、実際の診断または返り値を表示します。コードの編集はブラウザ内で行い、元の教材ファイルを変更しません。対応する実行時検査は検証済み Web callback で正確な位置を報告し、stack と通常 Core も明示的に選択できます。一部の最適化要求を含む教材は証明を保持する方式を初期選択します。一般のホストアクセスや任意のエラー情報の保証ではありません。詳しくは [実行機能の設計と検証](tools/run-in-book-design.md) を参照してください。
