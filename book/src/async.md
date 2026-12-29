# 10. cold async と Ready / Pending

たとえば純粋な整数計算なら、その場で結果が決まる。入出力では、現在は結果が準備されていなくても、その間に別の処理を進められる。Natk はこの違いを明示的な操作の状態と所有権として扱う。

## 10.1 cold async

**仕様**：async の処理は cold、すなわち作成しただけでは勝手に実行されない。駆動されて初めて本体や外部操作が進む。現行の一部の形式では、一般の Future を値として任意に保存するAPIは未実装である。まず直接 `await` する形式から始める。

```nk
{{#include ../../examples/codes/async-ready.nk}}
```

```sh
"$RUN" examples/codes/async-ready.nk
# 42
```

`answer()` は外部結果を待つ必要がないので、この例は Ready。`async` と `await` を含んでも実行時の中断が必ず発生するわけではない。最終 artifact の `no_suspend` 要求が確認されている。

## 10.2 実際に待つ処理

```nk
{{#include ../../examples/codes/async-pending.nk}}
```

```sh
"$RUN" examples/codes/async-pending.nk
# 42
```

これは `test::pending_once` が実際に Pending を作る**テスト専用**の操作である。数値は同じでも上の例と生成コードが異なる。ゲストは Pending の間、同じ命令を実行し続けない。ホスト側で操作の登録と再確認を行い、実際の完了後に再開する。

```text
cold → drive ── Ready ──→ 値を受領して完了
           └─ Pending → owned continuation + interest
                          ↓ 安全な登録・条件の再確認
                          ↓ 通知後に resume（通知だけは完了ではない）
                           Ready → 値を受領して完了
```

この登録と再確認が重要なのは、準備状況を調べてから眠るまでの短い間に通知が来ても見失わないためである。これは no-lost-wake の契約であり、単なる定期ポーリングとは異なる。

## 10.3 待機前の値を使い続ける

```nk
{{#include ../../examples/codes/async-pending-non-tail.nk}}
```

```sh
"$RUN" examples/codes/async-pending-non-tail.nk
# 17
```

`inner(10)` は結果11になる。`main` は待機前の値6を加える。コンパイラは意味を保てる限り、待機をまたぐ必要のない不変の値を再構成し、不必要な保存・復元を削減できる。動的な値や未解決の所有者は必要なら保持しなければならない。最適化によってホスト効果を再実行してはいけない。

## 10.4 非同期と並列

非同期の主目的は待機可能な操作の進行を管理すること。CPU上で複数の計算が本当に同時に走る並列処理とは区別する。仕様では worker 間の移動権限、コアに紐付く I/O、外部バッファの lease、Producer の要求回数、協調停止を考慮する。現在の bounded test-host はその一部を実証するものにすぎず、汎用 async ランタイムや任意の実ネットワークAPIではない。

**演習 10：** Ready と Pending の Wasm を出力し、`wasm-tools print` で import と export の違いを見比べる。同じ42でも何が追加で必要になるか説明する。
