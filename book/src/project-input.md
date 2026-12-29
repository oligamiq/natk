# 16. 入力を処理して結果を出力する

この章では、明示された入力を読み、その内容を処理し、出力資源を使う。汎用の同時I/Oを仮定せず、基準実装の2つの実用的な処理例を別々に実行する。

## 16.1 3バイトのチェックサム

```nk
{{#include ../../examples/codes/input-checksum.nk}}
```

```sh
out=$(mktemp -d)
printf ABC > "$out/input.txt"
"$RUN" examples/codes/input-checksum.nk --input-file "$out/input.txt"
# 198
```

`acquire()` で入力 owner を取得する。`length(&input)` と `byte(&input, i)` は owner を読み取り借用し、1バイトずつ合計する。A=65、B=66、C=67、合計198。`release(input)` は所有物を消費する。どのファイルを使うかはランナーで指定され、勝手に環境を検索することはない。この例の数値出力は runner の戻り値表示であり、出力ストリームを開いているのではない。

## 16.2 明示的にバイト列を組み立てて公開する

次のプログラムは4ワードの Block を作り、ASCII で `NATK` を表す4値を追加する。生成物として publish すると、許可した新規ファイルに出力される。

```nk
{{#include ../../examples/codes/publish-bytes.nk}}
```

```sh
out=$(mktemp -d)
"$RUN" examples/codes/publish-bytes.nk --arena-words 4 --output-file "$out/artifact.bin"
# 0
xxd "$out/artifact.bin"
# 00000000: 4e41 544b ... NATK
```

失敗時、`Publication::Err(owner)` に残った Block を `close` する経路がある。失敗したからといって誰かが自動的に所有物を消したとみなしていない。出力が新規ファイルであるという権限設定も、publish の責任と分離して記述する。

## 16.3 処理系自身にも同じ原理がある

`bootstrap/` には Natk で書かれたコンパイラがあり、入力 bundle を実際に読み、解析し、最終 Wasm を出力する。Rust の stage0 がコンパイルした stage1 を使って同じソースをコンパイルして stage2、さらに stage3 と進める。現在の実装された Core subset で、バイト単位の固定点が確認されている。基準 R49d1 の開発検証記録は stage1=2=3 の391322バイト、SHA-256 `069647332f5b34475116d89e158e1ec5b0e1973e0525cd5cb1af16efa1c020be`。この教程では完全固定点を新たに再実行したわけではない。全言語機能、全WASIターゲットの自己ホストまで達したと解釈しない。

詳細は `tools/verify_bootstrap.sh` と `natk-core/README.md`。既存スクリプトは所定の新規出力ディレクトリと Python 3（bundle 整形）、Rust/Cargo、wasm-tools を使用する。実験的な教材の `str16` や実行ランナーを単に使う場合、Python は不要である。

**演習 16：** 入力 `NATK` のチェックサムを計算して確かめる。明示的な出力を別の4バイトへ変更し、生成物のバイトと対応する文字を確認する。
