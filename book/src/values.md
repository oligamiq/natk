# 2. 値・型・変数

## 2.1 値に型を与える

最初に使う型は `u64` と `bool`。`u64` は0から 2^64−1 までの整数、`bool` は `true` または `false` である。他にも仕様上の数値型があるが、最初の実行例はこの確実に利用できる部分に限定する。整数リテラルは具体的な型の文脈に収まるか検査される。根拠なく既定型へ変換されるとは限らない。

```nk
{{#include ../examples/variables.nk}}
```

```sh
"$RUN" book/examples/variables.nk
# 8
```

`let` は名前と値を結び付ける。`let mut` を用いるとその名前に再代入できる。`base` は変更していない。`count` に `3` を足すと `8` になり、比較 `count > base` の結果が真なので `8` が返る。文末の `;` と、型指定の `:` に注意する。

## 2.2 暗黙の型変換でごまかさない

**失敗例**：

```nk
{{#include ../examples/negative-type.nk}}
```

```sh
"$RUN" book/examples/negative-type.nk
```

`expected U64, found Bool` という型エラーになり、非ゼロ終了する。`true` を整数の1に暗黙変換はしない。

## 2.3 算術と境界

`+`、`-`、`*` の `u64` 演算はオーバーフローを検査する。`/` と `%` はゼロ除算で異常となる。負数や他の数値型との混用は、本章の実装では試さない。

```nk
{{#include ../examples/negative-overflow.nk}}
```

**失敗例**：このプログラムはコンパイル上の型は正しいが、実行すると `wasm unreachable instruction executed` に相当する trap になる。結果がラップして0になることを暗黙に期待してはいけない。

## 2.4 文字列の小さな実行例

```nk
{{#include ../../examples/codes/string.nk}}
```

```sh
"$RUN" examples/codes/string.nk
```

表示は `竹`、改行、`Hello!`。この `str16` は現在の有限教材用型で、上限は文字数ではなく **UTF-8 16バイト**。動的な文字列の一般APIとは異なる。`竹` は UTF-8 で3バイト、`\n` は1バイトと考えれば、上限に収まるか確認できる。

**演習 2：** `variables.nk` の `count` を変更し、条件が偽になる入力で `0` が返るようにしてみる。`let mut` を `let` に変えた場合の診断も確認しよう。
