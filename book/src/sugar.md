# 補章： 省略形を展開して読む

最初の章では、通常の変数、関数、構造体、列挙型、制御構文でプログラムを書いた。ここからは短く書いたときに何が省略されているかを理解する。

## 型の推論

```nk
let base: u64 = 5;
let mut count: u64 = base;
```

```nk
let base: u64 = 5;
let mut count = base;
```

二つ目の型は右辺から推論できるため省略できる。これは任意のリテラルに無条件で既定型を与える規則ではない。最初の章では型指定を見せてから、分かる箇所のみ省略する。

## メソッドの呼び出し

**現行 CLI による実行例**（両方とも42を返す）。

```nk
{{#include ../examples/method-dot.nk}}
```

同じ型とメソッドに対して、呼出しの対象を先頭引数として明示できる。

```nk
{{#include ../examples/method-explicit.nk}}
```

```sh
natk run book/examples/method-dot.nk
natk run book/examples/method-explicit.nk
```

末尾の `next.get()` はこの例では `Counter::get(next)` と同じ対象へ解決される。dot 呼出しが所有オブジェクトの複製や借用を暗黙に強制するわけではない。`self` は値の receiver であり、`mut self` はその関数内で変更できる値の receiver。結果は型 `Self` で返す。

## エラーと所有権を省略していないか確認する

第6章では `match` で分岐する形と `?` を使う形を比較した。第7章では `&mut` を利用した呼出しに対し、型付き操作として所有物の返却が残ることを調べる。省略形は責任の免除ではない。

```sh
natk expand examples/codes/ownership.nk --stage lowered
```

このコマンドは、最適化前の型付き操作を表示する。実行可能な Natk ソースへ書き戻す機能ではない。
