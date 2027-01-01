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

基準 `89ea1c0` の CLI はいずれも非ゼロ終了する。最初の例の診断は限定されたソース検証後に物理的なコード生成を拒否したという意味であり、実行成功でもエラーのない完全な型検証でもない。後者はソースの領域関係そのものが曖昧である。名前付き領域を使っても Token を自動で取得できず、管理オブジェクトの生存・個々の割当ての生存・アクセス権は別々の条件である。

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

## 管理資源を実際に作る操作との関係（E2 のソース検証）

E1 のヘッダだけでは作成した管理資源を所有している根拠がない。E2 では、既存の型付きストレージの内部契約 `alloc::typed` を明示的に結び付ける（CLI はこの正規標準モジュールを登録済み）。その `open` が返す `Memory` を管理型の所有フィールドに移す形を認識する。次の例はその限定されたソース検証を示す。

```nk
{{#include ../examples/region-owner-witness.nk}}
```

`Memory` は管理資源自身を表すリソースで、普通の数値 ID ではない。`raw` フィールドに、正規モジュールに解決された `open(budget)` の結果を一度だけ移している。コンパイラは名前の綴りだけで `open` と判断しない。別のモジュールに同じ名前の関数があっても、その操作が同じ所有の根拠になるわけではない。

```sh
natk check book/examples/region-owner-witness.nk
# region signature source checked; public representation and owner provenance are not established
```

この例では E1 の status 122 から E2 のソース検証を通る status 119 に進む。CLI は依然非ゼロ終了し、`build` でも Wasm は生成しない。`open` が実際に呼ばれてストレージを確保したのではなく、コンパイラが「この操作で得た所有資源をこの管理型に移して返す」というソース上の限られた関係を認識したことを表す。

対応しているのは、一つの正規 `open` の結果を一つの直接の所有フィールドに納める範囲である。例えば `let d = open(budget);` と受けて一度だけ移す形も検査できる。一方 `Arena { raw: 0 }` は管理資源を作っていないため、status 122 で拒否される。コピー、別の `open` で置換、閉じた資源の返却や、一般的な分岐・複合型の構築はまだ検証範囲外である。

新規の領域の識別子が実行時に他の領域と混ざらない証明、返された包装を開いて呼出し側で扱う規則、ID とその個々の割当ての生存性、Token による可変アクセス、メモリ表現と物理生成は次の段階である。型付き内部契約のソースを結び付けたからといって、`alloc::typed` が一般に利用できる公開アロケータになったわけではない。

## 管理オブジェクトを移動して返す（E3a のソース検証）

E2 の `make` が作る管理オブジェクトを別の関数で受け取り、さらに別の名前へ移して返す。新しい構文を増やすのではなく、通常の `let` と `return` を使う。

```nk
{{#include ../examples/region-owner-repack.nk}}
```

`make(budget)` が返す所有資源の関係を `arena` が受け取る。`let moved = arena;` はこの所有資源のコピーではなく移動であり、元の `arena` を戻り値として再利用することはできない。`return moved` で同じ資源を包装して返す。戻り値の存在束縛の名前が `'a` から `'b` になっても、別の管理領域を作ったわけではない。新しい `open` を呼び出すことなく、元の抽象的な領域の識別子を保つ関係を検査している。

```sh
natk check book/examples/region-owner-repack.nk
# region signature source checked; public representation and owner provenance are not established
```

移動後の `arena` を返すように書き換えれば、所有資源を持つ位置の証明ができないため status 122 で拒否される。それぞれ `make` を呼んだ二つの独立した所有資源の片方を無視する場合も拒否される。現在の限定検証は、正規 `open` を起点とする循環のない一つの生成経路、スカラー引数、変更不可の `let`、名前間の移動、終端の戻り値を対象とする（呼出しの深さ32、文64まで）。任意の分岐やループ、入力所有者の包装はまだ検証していない。次の E3b では普通の関数で資源を終端処理する一つの形に範囲を広げる。

これも status 119 のソース検証までで、Wasm は生成されない。コンパイル時の抽象的な領域識別子を実行時のIDとして扱ったり、実際にメモリを割り当てたと解釈してはならない。

## 普通の関数で所有資源を終端処理する（E3b のソース検証）

存在束縛付きの管理オブジェクトを普通の関数で受け取ったとき、再包装して返すだけでなく、領域に属する資源を最後まで処理できることが必要である。E3b では次の限定された形を検証できる。これは**実行例ではなく、所有関係のソース検証例**である。

```nk
{{#include ../examples/region-owner-disposition.nk}}
```

`main` 内の `let arena=make(4)` は、新規の正規管理資源を持つ包装を受け取る。直後の `close(arena.raw)` はその包装の唯一の実際の `Memory` フィールドを消費する。別の領域の資源や別の `close` に置き換えることはできない。正規の `Closing` を二つの分岐で受け取り、`Closed` ならスカラー値を返し、`Busy(m)` なら返された資源を `finish(m)` へ移す。どの分岐でも所有資源を黙って捨てない。

この例は `open` 直後で予約枠や子要素がなく、その状態を変える中間操作もないため、正常な継続では `close` が `Closed` になることをソース上で確認する。Busy の再試行は返された所有資源を保つ経路として検査するものであり、一般の再帰の終了性や、任意の資源に対する無限再試行の安全性を証明するものではない。新規資源の単一の生成呼出し、任意の名前移動、正規の close、終端の網羅的な match とチェック済み u64 戻り値が検証対象である。

一方、次の `main` は管理資源を保持する `arena` を作ったまま、終端処理も返却もせず数値を返そうとするため拒否される。

```nk
{{#include ../examples/region-owner-discard.nk}}
```

```sh
natk check book/examples/region-owner-disposition.nk
# region signature source checked; public representation and owner provenance are not established
natk check book/examples/region-owner-discard.nk
# ordinary existential owner disposition not established
```

前者の Native status 119 は限定された所有関係のソース検証、後者の status 122 は終端処理の証明失敗を意味する。両方とも非ゼロ終了し、Wasm を生成しない。ブラウザの「実行」でも実際のコンパイラ診断が返る。前者の `return 42` が実行されたとみなしてはならない。

他のモジュールから管理領域を返す関数を導入する場合にも、実際の呼出しと終端処理の証明が必要である。単に import しただけでは根拠にならない。管理領域を一般に開いて任意の操作をする規則、割当て済みの ID や子資源の生存性、実行時の領域表現・物理 lowering は未実装である。

## 管理オブジェクトを普通の関数に移して戻す（E3c のソース検証）

E3b では、新規管理資源を受け取った普通の関数が直接終端処理した。E3c では、すでに所有する一つの管理資源を別の関数へ移し、同じ領域の所有資源として戻せる限定的な契約を検証する。

```nk
{{#include ../examples/region-owner-transfer.nk}}
```

`pass<'a>(a: Arena<'a>) -> Arena<'a>` の領域引数は呼出し側の領域との関係を表す。戻り値は `exists` で新しい領域を作る形ではない。内部の `let b = a` と `return b` は、管理資源をコピーせず、その所有位置を線形に移す。呼出し側の `let next=pass(arena)` では `arena` が移動済みとなり、`next` が同じ領域の唯一の所有者になる。元の資源に予約枠や子要素がないという既存の証明も引き継ぐため、この例では `next.raw` を閉じる契約を検証できる。

これまでの通常の領域付き関数における ID の関係検査は、所有資源の一意な移動を証明するものではない。E3c の線形移動の契約では、正規生成由来の一つの所有資源、同一の管理型と領域関係を持つ一入力・一出力、変更不可の名前移動、終端の名前の返却を別に検証する。任意の処理や効果を持つ関数、複数の管理資源の入力、新規割当てによる領域の置換はこの契約に含まれない。

次の例は移動済みの `arena` の資源を再使用しようとするため拒否される。

```nk
{{#include ../examples/region-owner-transfer-moved.nk}}
```

```sh
natk check book/examples/region-owner-transfer.nk
# region signature source checked; public representation and owner provenance are not established
natk check book/examples/region-owner-transfer-moved.nk
# ordinary existential owner disposition not established
```

前者は Native status 119、後者は status 122 であり、どちらも非ゼロ終了し Wasm は出力しない。移動済みの所有資源を二重に渡す、戻ってきた所有資源を捨てる、異なる管理型の関数を呼ぶことも拒否される。同じ綴りの型や関数を別のモジュールに定義しても、リンクされた型と呼出し先が一致する必要がある。

同じ限定的な移動契約を使い、E3a のように結果を存在束縛付きで再包装して返すことも検証できる。ここでも元の領域識別子を保つだけであり、新しい領域や実行時 ID を作るものではない。一般の所有資源の受け渡し、可変アクセス、割当て済みの子資源の生存性、物理 lowering は別段階である。

## 所有資源の終端処理を関数へ委ねる（E3d のソース検証）

E3b の普通の関数は、管理オブジェクトの内部フィールドを自ら閉じた。E3c では管理オブジェクトを別の関数に移して戻せる。次の E3d では、終端処理そのものを別の関数に委ね、呼出し側は内部フィールドに触れずにすむ。

```nk
{{#include ../examples/region-owner-dispose.nk}}
```

`dispose<'a>(a: Arena<'a>) -> u64` は、すでに根拠がある一つの生存中の所有資源を受け取り、その資源を消費してスカラー値を返す限定的な契約である。E3c の `pass` と異なり、管理オブジェクトは戻らない。呼出し側から渡した領域識別子を、新しい領域として作り直すこともない。

`dispose` の宣言を読むだけで管理資源の生存や所有を仮定できるわけではない。コンパイラは、宣言にある正規の `close(a.raw)`、正規の `Closing` の網羅的な match、Closed のスカラー値、Busy が返した所有資源の `finish(m)` への移動を検証する。呼出し側では、E2/E3a の正規生成による、予約枠・子要素を持たない一つの実際の所有資源が必要である。その根拠に対して契約を適用し、所有資源をちょうど一度消費する。E3c の線形移動を経由した後の所有資源にも、この条件が保たれていれば適用できる。

公開関数 `dispose` に終端処理を置くことで、管理型を宣言したモジュール内に非公開の `raw` フィールドを保つ構成を取れる。実際のモジュール結合試験も同一モジュールの非公開フィールドへの処理を検証し、別モジュールから非公開のフィールドに勝手にアクセスする形を拒否する。これは一般的なアロケータのカプセル化実装を完成したという意味ではない。

次はあらかじめ `let b=a` で所有資源を移動したにもかかわらず、元の `a` を `dispose` に渡しているため拒否される。

```nk
{{#include ../examples/region-owner-dispose-moved.nk}}
```

```sh
natk check book/examples/region-owner-dispose.nk
# region signature source checked; public representation and owner provenance are not established
natk check book/examples/region-owner-dispose-moved.nk
# ordinary existential owner disposition not established
```

前者は Native status 119、後者は status 122。どちらもソース検証段階の非ゼロ終了で、Wasm を出力しない。宣言に合う実際の呼出しを証明できない場合、別の管理型の関数や別の `close` を使う場合、返った Busy の資源を捨てる場合にも拒否が必要になる。

現在の範囲は、普通の関数の終端にある `return dispose(a)` または対応する末尾式である。たとえば `let n=dispose(a); return n;` のように途中の式として結果を受け取ってから返す形は、この段階の検証対象外であり、一般的な所有権規則として誤りだと決めつけるものではない。任意の入出力形状、割当て済みの子資源、一般の分岐やループでの処理、終了性・実行表現・物理 lowering は次の独立した検証課題である。

**演習：** 二入力の領域に名前を別々に付け、出力を一方に固定する関数を考える。どちらの入力を返せるか、条件分岐ごとに説明する（この段階ではソース関係のみ）。
