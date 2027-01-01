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

**演習 5：** `span.end` を13に更新したときの結果、`checked(false)` の場合の結果を予想して試そう。
