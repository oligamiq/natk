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

基準 `4748d53` の CLI はいずれも非ゼロ終了する。最初の例の診断は限定されたソース検証後に物理的なコード生成を拒否したという意味であり、実行成功でもエラーのない完全な型検証でもない。後者はソースの領域関係そのものが曖昧である。名前付き領域を使っても Token を自動で取得できず、管理オブジェクトの生存・個々の割当ての生存・アクセス権は別々の条件である。

## 管理型に領域を持たせる（A1・A2 のソース検証）

採用した案Aでは、管理型の領域引数 `'a` と、その管理下の ID に付く領域を型の上で関係づける。`Memory<'a>` や `Slab<'a>` は管理型の設計上の名前であり、ここでは実際にソース検証できる最小の自作型 `Store<'a>` を使う。

```nk
{{#include ../examples/region-aggregate.nk}}
```

`List<'a>` の `nodes` は同じ領域引数を持つ `Store<'a>`、`head` は Node の ID を含む Option、`tail` はさらに入れ子になった組である。`Store` はこの例ではサイズを表すフィールドしか持たず、実際に Node を格納する Slab ではない。A1 で管理型の領域引数と直接の ID フィールドを、A2 で Option やタプルの内側も再帰的に検査できるようになった。

フィールドで使う領域は、構造体の宣言で明示的に束縛する必要がある。例えば `head: Option<Node @ id<'b>>` はこの `List<'a>` の宣言にない `'b` を使うため拒否される。`head: Option<Node @ id>` のようにフィールドの領域を省略することもできない。関数の省略規則とは異なる。

```sh
natk check book/examples/region-aggregate.nk
# region signature source checked; public representation and owner provenance are not established
```

この診断はソース関係の検証まで進んだことを表す。管理オブジェクトの生成、割当て・削除・ID の生存性やアクセス権を証明したわけではない。

## 容器やタプルを関数で受け渡す（A3 のソース検証）

次は異なる領域の ID を一つの値に入れ、値全体を関数に渡す例である。A3 では容器・タプルの形状と、その内部の個々の領域関係を保ったまま、普通の関数呼出しと戻り値の関係を検査できる。

```nk
{{#include ../examples/region-compound.nk}}
```

`keep` の `'a` と `'b` は関数の中だけの名前であり、呼出し側 `forward` の `'x` と `'y` にそれぞれ対応する。Option 内の Node と第2要素の Node の関係を別々に追うため、戻り値を `(Option<Node @ id<'y>>, Node @ id<'x>)` と宣言するだけでは入れ替えられない。`return alias` の型と領域関係が一致しないため拒否される。

同じ名前の領域が複数の入力位置に現れる場合は、すべて同じ入力領域に対応しなければならない。異なる形式領域を同じ実際の領域へ対応づけることはできる。領域を省略した出力は、入れ子のすべての入力位置を調べた結果、異なる入力領域が一つだけの場合に限って決まる。上の `forward` のように二つの入力領域があり得るなら、出力の領域名を明示する。

```sh
natk check book/examples/region-compound.nk
# region signature source checked; public representation and owner provenance are not established
```

A3 の検査は、入力された複合値をそのまま受け渡す範囲に限られる。領域付き値の新規構築、分解、フィールド参照・更新、メソッド、管理オブジェクトと ID を一緒に返す規則、物理メモリの読書き、Token による可変アクセスや並行アクセスは未実装の段階である。有効なソース関係でも Native の物理生成ゲートは status 119 となり、CLI は非ゼロ終了し Wasm を出力しない。上記を動作する双方向リストとして扱ってはならない。

## 新しい管理領域を返すための存在束縛（E1 の構文・ヘッダ検証）

これまでの `fn keep<'a>(x: Arena<'a>) -> Arena<'a>` は、呼出し側から受け取った領域を保つ関数の形である。では、入力側に管理領域がなく、新規に作った管理オブジェクトを返す関数はどう書くか。

採用した案では公開型を `Arena<'a>` のまま保ち、`fn new_arena() -> exists<'a> Arena<'a>` のように戻り値だけに `exists<'a>` を明示する。次は新規管理領域を返すためのヘッダを検査する**意図的に未完成の例**であり、コンストラクタの実装例ではない。

```nk
{{#include ../examples/region-existential.nk}}
```

通常の `fn f<'a>(...)` の `'a` は、入力型との関係を呼出し側が満たすための束縛である。`exists<'r> Arena<'r>` の `'r` は戻り値の型の中だけで有効な束縛である。具体的にどの領域に属するかは包みの中に隠され、入力の型にはこの名前を使えない。結果の利用側はその包みを開く際に領域の実体を識別する必要がある。新規管理オブジェクトを正しく構築した場合に新しい領域の識別子（brand）が作られ、既存の管理オブジェクトを移動・包装して返す場合には元の識別子を保つ。`exists` という記法自体が領域や管理オブジェクト、アクセス権を生成するわけではない。

E1 では、戻り値専用の束縛、名前の重複、未宣言・未使用の領域、戻り値の型の形状を調べる。例えば、通常の `fn new_arena<'r>() -> Arena<'r>` は入力に由来しない領域を返そうとするため拒否される。また `fn bad(x: Arena<'r>) -> exists<'r> Arena<'r>` の `'r` は戻り値専用であり、入力側で宣言された領域ではないため拒否される。

```sh
natk check book/examples/region-existential.nk
# existential result owner construction or packing not established
```

Native の status 122 は、存在束縛のヘッダは検査したが、管理オブジェクトの生成や包装時の所有の根拠を確立できていないことを表す。A1〜A3 の status 119 とも、通常の関数の入力に由来しない領域を拒否する status 124 とも異なる。`return 0` はこのヘッダ検査を示すためのダミーであり、Arena を構築する処理ではない。CLI は非ゼロ終了し、Wasm は生成しない。

次の E2 では、実際の管理資源を作る操作から新しい識別子と所有の根拠を得て、それを保持したまま返し、包装を開く規則を具体化する予定である。管理対象 ID の利用には管理オブジェクトと各割当ての生存、可変操作には別途アクセス権の根拠が必要となる。これらは E1 の存在束縛だけでは証明されない。

**演習：** 二入力の領域に名前を別々に付け、出力を一方に固定する関数を考える。どちらの入力を返せるか、条件分岐ごとに説明する（この段階ではソース関係のみ）。
