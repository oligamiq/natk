# 5. 構造体・列挙型・パターン

構造体（積型）は複数のフィールドを一つの値にする。列挙型（和型）は取り得る状態のどれか一つを表す。

## 5.1 構造体

```nk
{{#include ../examples/struct-basic.nk}}
```

```sh
natk run book/examples/struct-basic.nk
# 7
```

`Span` の `start` と `end` は同時に存在するフィールド。名前を指定して初期化し、可変な `span` の `end` を更新して差を返す。

## 5.2 列挙型と match

```nk
{{#include ../examples/enum-basic.nk}}
```

```sh
natk run book/examples/enum-basic.nk
# 43
```

`Status` は `Good(u64)` または `Bad(u64)`。`match` でどちらかを判定し、フィールドを束縛する。片方を省いて成功だけ仮定することはできない。

## 5.3 積型と和型

構造体は全てのフィールドを同時に持つ型、列挙型はいずれかの状態を持つ型である。次章以降でエラー処理の省略形や所有権を扱う。

## 5.4 トレイトと具体型の実装

`trait` は型が提供する関数の契約を宣言する。`impl Value for Counter` は具体型 `Counter` に対する `Value` の実装である。`Self` はその実装の具体型を表す。

```nk
{{#include ../examples/trait-concrete.nk}}
```

```sh
natk run book/examples/trait-concrete.nk
# 42
```

ここでは `Counter::value(c)` の呼出し先をコンパイル時に決める。実行時にオブジェクトの種類を調べたり、動的ディスパッチを行ったりする例ではない。関数の宣言と実装の型は一致する必要がある。

### 実装の不足と呼出しの曖昧さ

必須の関数を実装しないと、呼び出さなくてもエラーになる。

```nk
{{#include ../examples/trait-missing.nk}}
```

また、同じ型に対し可視な二つのトレイトが同名の関数を提供する場合、`Counter::value(c)` だけでは呼出し先を決められない。

```nk
{{#include ../examples/trait-ambiguous.nk}}
```

どちらかの実装を勝手に選ぶのではなく、コンパイル時に拒否する。トレイトは宣言の同一性で区別され、別のモジュールにある同名の宣言を同じ契約として扱わない。これらの例は具体型の静的な関連関数呼出しであり、一般的なトレイトオブジェクトや動的ディスパッチではない。

## 5.5 ジェネリクスとトレイト境界

`<T: Value>` は型引数 `T` に `Value` の実装を要求する。関数本体では `T::value(x)` を契約に基づいて呼び出せる。

```nk
{{#include ../examples/trait-bounded.nk}}
```

```sh
natk run book/examples/trait-bounded.nk
# 42
```

呼出し `read<Counter>(c)` では、具体型 `Counter` が同じ宣言の `Value` を実装していることを確認してから、その具体型向けに関数を特殊化する。呼出しの検証と選択はコンパイル時に行う。

次の例は同じ名前・引数・戻り値の関数を `impl Counter` で提供しているが、`impl Value for Counter` がない。関数の形が似ていても、宣言された契約の実装とはみなされない。

```nk
{{#include ../examples/trait-bound-missing.nk}}
```

### where 節で境界を書く

同じ境界は、関数の型引数一覧から分離して戻り値の型の後に `where` 節として記述できる。次は先ほどの `read<T: Value>` と同じ契約を表す。

```nk
{{#include ../examples/trait-where.nk}}
```

```sh
natk run book/examples/trait-where.nk
# 42
```

現在は通常の同期関数の型引数ごとに一つの明示境界を指定できる。異なる型引数の境界は `where T: Value, U: Other` のようにコンマで列挙する（末尾のコンマは付けない）。同じ型引数への重複指定や未宣言の型引数は拒否される。任意の複合境界、ジェネリック型定義や関連関数への境界、トレイトオブジェクトなどはここで扱わない。

## 5.6 関連型

前節の `Value` は必ず `u64` を返した。実装する型によって結果の型も変えたい場合は、トレイトで関連型を宣言する。

```nk
{{#include ../examples/trait-associated.nk}}
```

```sh
natk run book/examples/trait-associated.nk
# 42
```

`type Item;` は各実装が決める型の名前である。`Self::Item` はその実装の `Item` を指す。`Counter` では `u64`、`Switch` では `bool` と定義しているため、それぞれの `value` の戻り値も異なる。

`read<T: ReadValue>` の戻り値 `T::Item` は、具体型 `T` に対する `ReadValue` の実装から決まる。同じ `read` 関数でも、`read<Switch>(s)` は `bool`、`read<Counter>(c)` は `u64` を返す。これはコンパイル時の特殊化であり、実行時に型を調べて変換しているのではない。`Counter` の `type Item = u64;` を `type Item = bool;` に変更すると、`value` の宣言と実装が一致しなくなり拒否される。

現在の Native の対応は通常の同期ジェネリック関数のシグネチャと有限の関連型契約に限る。詳しい対応範囲は[付録C](status.md#トレイト追補)を参照する。

**演習 5：** `span.end` を13に更新したときの結果、`checked(false)` の場合の結果を予想して試そう。
