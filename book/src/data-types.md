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

どちらかの実装を勝手に選ぶのではなく、コンパイル時に拒否する。トレイトは宣言の同一性で区別され、別のモジュールにある同名の宣言を同じ契約として扱わない。これらの例は具体型の静的な関連関数呼出しであり、一般的なトレイトオブジェクト、動的ディスパッチやジェネリック境界を教えるものではない。

**演習 5：** `span.end` を13に更新したときの結果、`checked(false)` の場合の結果を予想して試そう。
