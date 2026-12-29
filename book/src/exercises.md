# A. 演習の答え

各章の演習を試してから読むこと。実験は元ファイルを変更せず、別の教材ファイルで行う。

1. `return 73;` なら runner の stdout に73が表示される。これは値の返却。`stdout()` と `write_all` の例は actual host I/O を発生させている。
2. `count = count - 3;` のように（underflowしない範囲で）`count <= base` を作ると条件が偽となり0を返す。`let mut count` を `let count` に変更すると `assignment to immutable binding` の診断になる。
3. 1+3+5+7+9+11=36。別実装は `book/examples/solution-sum.nk`。次のように動く。

   ```nk
   {{#include ../examples/solution-sum.nk}}
   ```

   `"$RUN" book/examples/solution-sum.nk` の結果は36。

4. 返り値は16進表現で `0x28208a20a08a28ac`。2、3、5、7のビットは1。0、1、4、9は0。64未満の素数は18個。表示された値そのものを素数の数と誤解しない。
5. `Span` の `end=13`、`start=2` なら11。`propagate(false)` は `Result::Err(7)` を返す。成功経路だけを仮定しない。
6. `double(true)` は `Ok(20)`、`double(false)` は `Err(7)`。実行例の main がどちらの結果も値として返すため、出力はそれぞれ20と7になる。
7. `finish(counter)` で所有者が移動済みになる。その後の `read(&counter)` は拒否される。`finish` より前に読み取り借用し、呼出しから正常に owner が戻った後ならよい。
8. 3ワードを要求するため予算2では失敗、8では成功する。実際に確保した Block を閉じないと Provider はまだ所有物を発行中であり、元の provider を終了できない。`close` は単なる局所変数の削除ではない。
9. `square(7)` は49。`--module` を省くと `unknown imported module path`。例の runner は `tutorial::math` のファイルを自動で探すパッケージマネージャではない。
10. Ready の例は host import も resume export も不要。Pending は host の開始・完了取得とゲストの再開経路を必要にする。実際の出力を `wasm-tools print` で観察する。
11. 1回目は14バイトを新規作成する。2回目は既存名なので `I/O error kind=1, written=0` となり非ゼロ終了する。別の新規ディレクトリでは成功し、元のファイルは保存される。
12. `return selected;` にした場合は `live nonCopy owner with MustSettle task obligation` で拒否される。Pending に状態保存等の hard requirement を付けても、物理的に残る `pair_wait_async` と continuation のため `optimization requirement async_save: retained` で失敗する。
13. 拒否された場合は実際に残る Task と Offer を処分または再利用できる形で返す。転送が成立した場合にのみ receipt を経由して宛先が ownership を得る。停止要求はまだ terminal acknowledgement ではないので、終端を観測し ticket を take することが必要になる。
14. `dynamic` の x は一般の関数引数である。この基準例の `computation` は retained なので hard requirement は失敗する。最適化の命令によって実際に必要な計算を無視することは許されない。
15. P1 は Core module と標準 `_start` を持つ。P3 は Component Model の native async interface を公開し、core callback などが内部に存在する。WASI P3 を P1 import の別名だと解釈しない。
16. `NATK` の ASCII 値は78+65+84+75=302。`publish-bytes.nk` の4つの数値を例えば65,66,67,68に変えれば ASCII `ABCD` を表す。同じ新規出力 path の再利用は拒否されるので別名を使う。
