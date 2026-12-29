# 9. モジュールと標準ライブラリ

ファイルを分けることは、責任と依存を整理することにもなる。Natkでは標準ライブラリの関数と利用者が定義した関数を同じ通常の言語機構で解決することを目指す。

## 9.1 自分でモジュールを用意する

**実行例**：まず `book/examples/module-math.nk` を見る。

```nk
{{#include ../examples/module-math.nk}}
```

呼出し側 `book/examples/module-main.nk`：

```nk
{{#include ../examples/module-main.nk}}
```

```sh
"$RUN" book/examples/module-main.nk --module tutorial::math book/examples/module-math.nk
# 36
```

`pub` は外部のモジュールから参照可能な関数であることを示す。`use` で必要な名前を明示する。このランナーでは `--module` でモジュール名とファイルの対応を指定する。既存の標準モジュールは処理系に登録されている。現在の Rust Cargo のように Natk パッケージを外部レジストリから自動解決する仕組みを仮定しない。

## 9.2 現在のライブラリ構造

```text
library/
  core/result.nk             有限の結果型
  alloc/words.nk              明示的な有限ストレージ
  alloc/publish.nk            生成物を書き出すホスト権限
  std/io/                     入力・出力・書込み方針
  std/fs/mod.nk               新規ファイルの取得
  std/task/                  固定二操作・タスク等の実験的実装
runtime/
  core-wasm/                 明示ホストABI
  wasi/p1/, wasi/p2/, wasi/p3/ 選択された標準ABI
```

ソースライブラリは低レベルの `#[host(...)] extern ...` を明示することがある。この記法はホストと結び付く境界であり、未知のホスト関数を好きに呼び出せる仕組みではない。正確な型、権限、バッキングの組合せを検査し、不明な組合せは拒否する。

同じソースで、利用者側が選ぶターゲットにより実行環境の分担が変わる。一般的なメモリ・I/Oバックエンド選択を無制限にできるという意味ではない。利用者が指定しない資源をライブラリが勝手に選ばない設計と、現行の限定実装を区別する。

**演習 9：** 呼出し側を `square(7)` に変更する。`--module` を外した場合、名前をどこから解決できないか診断を読む。
