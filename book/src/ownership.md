# 7. 所有権・借用・移動

**この章の目標：** 値がどこに属し、どの操作で責任が移るかをコードから読めるようにする。

## 7.1 Copy と nonCopy

小さな Copy 値の複製は、同一の外部資源を二重に管理することとは異なる。`#[noncopy]` とした値は、単なる値引数に渡すことで所有者が移動する。移動元から同じ所有物を再度使えない。資源は、成功時だけでなくエラーや通常の早期復帰でも所有者が残るようにしなければならない。

```nk
{{#include ../../examples/codes/ownership.nk}}
```

```sh
"$RUN" examples/codes/ownership.nk
# 84
```

`counter` の初期値は41。`increment(&mut counter)` は同じ所有物に一時的に可変アクセスを与える。`read(&counter)` は読み取りだけ。呼出しが戻った後は、元の `counter` が使える。`finish(counter)` は値を消費する。この時点で所有者は呼出し先に移る。

## 7.2 図で追う

```text
main が Counter を所有
    │
    ├─ &mut を貸す → increment → 返却（値42）
    ├─ & を貸す   → read      → 返却（読取42）
    └─ 所有権移動 → finish    → 42、Counterの責任終了
```

`&T` / `&mut T` は Natk の意味論上の借用であり、現行 strict Core Wasm では必ずしも生ポインタやアドレスに変換されない。有限例ではスカラーレーンの受け渡し・戻しによって所有者を表現する。Rust のポインタやアドレスに関する規則をそのまま移植した言語だと思ってはいけない。

## 7.3 省略されている返却を確認する

読み取り・更新で owner を返すことを明示した、同じ計算の別実装も書ける。これは現在のコンパイラから復元したソースではなく、責任の受渡しを明示する等価な実行例である。

```nk
{{#include ../examples/owner-explicit.nk}}
```

```sh
natk run book/examples/owner-explicit.nk
# 84
```

元の借用を使った例でも結果は84。戻り値で owner を受け取り直すことは、元の例の「貸したものが戻る」関係に対応する。この明示実装と実際の内部 lowering を混同しない。

```sh
natk expand examples/codes/ownership.nk --stage lowered
```

この例の `increment(&mut counter)` には型付き操作 `loan_mut` と、呼出し後の `restore_owner` が残る。`read(&counter)` にも `loan_shared` と `restore_owner` がある。一方、`finish(counter)` の後にはその owner の返却がない。これは現行の実際の型付き lowering の表示である。

## 7.4 二重消費を拒む

```nk
{{#include ../examples/negative-owner.nk}}
```

```sh
"$RUN" book/examples/negative-owner.nk
```

`use of moved or currently transferred owner` の診断になる。`redeem(t)` は `t` を消費するから、二回目は使えない。コンパイラの診断で、値の名前と責任が違うことを確かめよう。

## 7.5 必ず終了させる責任

**仕様**：生きている非同期の残余、タスクハンドル、I/O の lease のような MustSettle 資源は、無視・上書き・通常の暗黙 Drop では責任が消えない。適切な完了、引継ぎ、または協調停止後の回収が必要である。処理系は現在、限定された資源型・グラフでこれを検査している。任意のユーザー型や全ての制御フローが実装済みではない。

**演習 7：** 84 を返す例で `finish(counter)` の直後に `read(&counter)` を加えて試す。どの時点の借用なら許されるかを説明する。
