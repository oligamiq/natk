# 補章： ID と管理領域（検証と設計）

ここからは通常のプログラムを書くために必須ではない、Natk 固有の管理領域を扱う。

## 省略形を先に読む

通常の `Counter` 値は、構造体そのものを渡す。管理されたメンバーを指す ID を値とは区別するための型表記が `Counter @ id` である。領域を省略した一入力の関数なら、出力がどの入力領域に由来するか一意に解決できる。

**領域ソース検証例（まだ実行不可）**：

```nk
{{#include ../examples/region-elided.nk}}
```

同じ関係を明示するなら、`fn identity<'a>(x: Counter @ id<'a>) -> Counter @ id<'a>` と書く。名前付き領域は必ず関数の型パラメータリストで明示的に宣言する。各入力の省略は独立した推論変数であり、出力の省略で二つの異なる入力領域を勝手に選ぶことはない。

## 複数の値を受け取る場合

```nk
{{#include ../examples/region-named.nk}}
```

ここで `x` と `y` の型は同じ領域に所属するという制約を持つが、同じオブジェクトを指す必要はない。別々の割当てでもよい。同じ構造体型の別の管理オブジェクトが発行した ID を混ぜてよいという意味ではない。

次の例では二入力が独立した領域のままであるため、出力がどちらに依存するか一つに定められない。

**拒否例**：

```nk
{{#include ../examples/region-ambiguous.nk}}
```

```sh
natk check book/examples/region-named.nk
# region signature source checked; public representation and owner provenance are not established
natk check book/examples/region-ambiguous.nk
# ambiguous output region; exactly one input region is required for elision
```

基準 `b386e60` の CLI はいずれも非ゼロ終了する。最初の例の診断は限定されたソース検証後に物理的なコード生成を拒否したという意味であり、実行成功でもエラーのない完全な型検証でもない。後者はソースの領域関係そのものが曖昧である。名前付き領域を使っても Token を自動で取得できず、管理オブジェクトの生存・個々の割当ての生存・アクセス権は別々の条件である。

## 管理型に領域を持たせる（採用設計・実装未完）

2027年1月1日に採用した案Aでは、管理オブジェクトの型が明示的な領域引数を持つ。

```text
struct List<'a> {
    nodes: Slab<'a>,
    head: Option<Node @ id<'a>>,
    tail: Option<Node @ id<'a>>,
}
```

この例は目標とする型関係の概念図であり、現在のコンパイラで実行できるソースではない。メモリ管理型が発行した ID と head / tail の所属領域を同じ `'a` で表す。具体的な管理型の種類、メモリ表現、独自アロケータの実装と置換は別の設計軸である。

管理オブジェクトを新規作成して ID と一緒に返す規則、物理的な格納と読書き、削除後の生存性、並行アクセス権の証明は今後の実装範囲。上記の表記だけでこれらの能力が付与されるわけではない。

**演習：** 二入力の領域に名前を別々に付け、出力を一方に固定する関数を考える。どちらの入力を返せるか、条件分岐ごとに説明する（この段階ではソース関係のみ）。
