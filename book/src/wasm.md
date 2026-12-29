# 15. Wasm と WASI P1 / P2 / P3

同じ `.nk` のソースから生成する artifact でも、実行先のABIは異なり得る。選択したターゲットと source-level の権限を混同しない。

## 15.1 Core Wasm

Core Wasm の純粋計算例は、ゲストメモリなしで `_start` に実際の main を公開する。標準 WASI の command ABI と同義ではない。Natk ランナーはその返り値を source-level の型に応じて表示する。Wasmtime の通常 `run` も返り値を読み取れるが、現在のCLIでは実験的返り値に関する警告が付くことがある。

```sh
out=$(mktemp -d)
"$RUN" book/examples/return-value.nk --emit-wasm "$out/value.wasm"
wasm-tools validate "$out/value.wasm"
wasmtime run "$out/value.wasm"
```

正しい入口を処理系が生成するため `--invoke` は要らない。明示 I/O を使う Core Wasm は `natk.stdout.v1` 等の専用ホスト機構を利用するため、通常の Wasmtime だけで全てを動かせるわけではない。専用ランナーで駆動する。

## 15.2 3つの標準 WASI ターゲット

```sh
out=$(mktemp -d)
"$RUN" examples/codes/hello-world.nk --emit-wasm "$out/core.wasm" > "$out/core.txt"
for target in wasi-p1 wasi-p2 wasi-p3; do
  "$RUN" examples/codes/hello-world.nk --target "$target" --emit-wasm "$out/$target.wasm"
  wasm-tools validate "$out/$target.wasm"
  wasmtime run "$out/$target.wasm" > "$out/$target.txt"
  cmp "$out/core.txt" "$out/$target.txt"
done
wc -c "$out"/*.wasm
cat "$out/wasi-p3.txt"
```

この版の Hello World 実測（1回14バイトの stdout）：

| ターゲット | 形式 | 実測サイズ |
| --- | --- | ---: |
| Core | 明示ホスト import、guest memoryless | 333 B |
| P1 | Core Wasm / `wasi_snapshot_preview1` | 679 B |
| P2 | Component Model / WASI 0.2.12 | 2247 B |
| P3 | Component Model / WASI 0.3.0 の native async | 2712 B |

P1 では `fd_write` 等、P2 では stream と poll、P3 では native stream/future callback を使う。いずれも現行では有限の stdout/file 例を標準ABIへloweringしたもの。P1に一般のguest async executorがあるとは言えない。P2/P3は古いP1 adapterの別名ではない。`wasm-tools component wit` で component の interface を確認できる。

```sh
wasm-tools component wit "$out/wasi-p3.wasm"
```

## 15.3 メモリプロファイルの違い

WASI の標準ABIは受け渡し用の明示バッファや continuation を必要にする。本書で示した P1/2/3 の有限出力形式は固定メモリ・明示的転送領域を使い、データ領域を持ち得る。厳格な Core memoryless profile と同じではない。サイズやメモリ有無を単独で優劣とみなすのではなく、同じソース意味とどのランタイムに適合する必要があるかを確認する。

ファイル版には新規出力権限を明示する。既存の出力を上書きしないよう新規ディレクトリを使う。

```sh
out=$(mktemp -d)
mkdir "$out/files"
"$RUN" examples/codes/hello-file.nk --target wasi-p3 --emit-wasm "$out/file.wasm"
wasmtime run --dir "$out/files" "$out/file.wasm"
cat "$out/files/output.txt"
```

基準コミットでは同じファイル例の Core / P1 / P2 / P3 全4経路で実データ14バイトを確認した。個々の ABI で失敗やキャンセルの情報量、進行方法、実行可能なAPIが異なることを忘れない。

**演習 15：** P1 と P3 の `wasm-tools print` を比較する。メモリや輸入関数だけではなく、実行入口がどの形式に現れるか確かめる。
