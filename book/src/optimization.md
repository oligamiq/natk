# 14. 最適化の要求と検証

第4章では通常の関数だけで素数の篩を書いた。同じ計算に Natk 固有の要求を追加した既存例は次の通り。

```nk
{{#include ../../examples/codes/sieve-of-eratosthenes.nk}}
```

`#[require(no_alloc, no_suspend)]` は割当てと中断が不要であることを検証させる指定であり、計算そのものを変更する命令ではない。


高速だろうと推測するのではなく、プログラムのどの処理が本当に最終出力から消えたかを確認できることが Natk の採用済み仕様の一つである（SPEC-OPT-037-001〜004）。

## 14.1 hard requirement と advisory expectation

| 注釈 | 現行の意味 |
| --- | --- |
| `#[require(...)]` / `#[require_eliminated(...)]` | 指定条件を証明できなければコンパイル失敗。 |
| `#[expect(...)]` / `#[expect_eliminated(...)]` | 未達・Unknown を警告／レポートし、条件自体は実行効果を持たない。 |

これらはプログラムの意味を変える命令ではない。検証はコンパイラが制御する最終 artifact に対して行う。特に記号や関数名の消滅、最適化前の IR、実際のCPU上の未知のJIT挙動だけを根拠にしない。

```nk
{{#include ../../examples/codes/optimization.nk}}
```

```sh
"$RUN" examples/codes/optimization.nk --optimization-report
# stdout: 2049
```

`32 * 64` は2048に定数化され、必要な overflow_check が安全に消える。`if true` の条件分岐は消えるが、選ばれて実行される `dynamic(n)` は別である。`dynamic` の `x+1` については、この基準例で computation Retained の非致命的警告が出る。`if` の反対側にある `1 / 0` は実行されないが、型・所有権の正しさは検査される。

## 14.2 非同期も検査する

```nk
{{#include ../../examples/codes/async-inline-proof.nk}}
```

```sh
"$RUN" examples/codes/async-inline-proof.nk --optimization-report
# stdout: 4
```

Ready の helper は不要な中断・保存・復元を持たず、実際の Pending の helper については保存・復元が残ることを診断から確認する。call が消えたことと計算が消えたことは異なる。「インライン化したからコストゼロ」とは限らない。

**失敗例**：本当に Pending を起こす関数へ `require(no_suspend)` を付ける。

```nk
{{#include ../examples/negative-require.nk}}
```

```sh
"$RUN" book/examples/negative-require.nk
```

`optimization requirement no_suspend: retained` が出て拒否される。この例を通すために、ホスト待機を省いたり偽の Ready に変えたりしてはいけない。

## 14.3 何を確かめるか

| 独立した確認項目 | 意味 |
| --- | --- |
| branch | 条件分岐が残っているか。 |
| computation / call | 指定計算自体または call 命令の有無。インライン化に注意。 |
| bounds_check / overflow_check | 証拠に基づく検査の省略。誤った入力の意味を変えない。 |
| guest_memory / guest_alloc | 選択ターゲットの guest 側のメモリ・割当ての有無。 |
| async_save / async_restore / async_state_transition | 待機前後の状態保存・復元・遷移が物理的に残るか。 |

これらの範囲の証明は、現在の処理系ではターゲット・コード形状などに依存する。Unknown を Verified と読まない。特に opaque なホスト呼出しから allocation や suspension の全面的不在を推測してはならない。実際の2操作の例は [第12章](select.md) で最終 artifact を比較済みである。

**演習 14：** `dynamic` の `expect_eliminated(computation)` を `require_eliminated(computation)` に変えて、動的な式が残るとコンパイルがどうなるか確かめる。
