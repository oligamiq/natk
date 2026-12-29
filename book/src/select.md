# 12. I/O 多重化・select2・残余

この章では、2つの非同期操作を同時に扱うときの「どちらが値を返したか」に加え、「まだ終わっていない操作は誰が所有しているか」を考える。

## 12.1 単に先着結果を返すだけでは不十分

**採用済み仕様**（async r1.24、SW-CON-004/005/015/016/020/024/025）：通常の `select2` は先に確認できた完了と、残った側の owned residual を返す。残った処理を暗黙にキャンセル・破棄してはいけない。後で完了させる、協調停止して終端回収する、又は責任を別の適切な所有者へ引き渡す必要がある。

```text
左操作 ─┐                         ┌─ 左の完了結果
        ├─ typed Co-Drive select ─┤
右操作 ─┘                         └─ 右の生きた残余（所有権）
```

標準選択は左優先の観測規則を持つ。fair 版は caller-owned cursor などの明示された状態で同時成立時の優先度を回す。期限と完了が定義された同じ観測で成立していれば完了を優先する。単に早いOS時刻や「どちらが実際に先に開始したか」を推測する契約ではない。

待機では Runnable の駆動と Parked の interest を区別する。安全な arm/recheck を満たすまで眠らず、通知は再駆動の許可であって完了そのものとは扱わない。Ready のときに余分な登録・駆動・先読みを行うと観測可能な効果が変わる場合がある。

## 12.2 実験的な2操作のテストプログラム

`book/examples/select-demo.nk` は `std::task::test` テスト用 provider と、通常の Natk ソースで書かれた `std::task::select2_async::select2` を使う。実装済みの有限テストプロファイルであって、実ファイル・ソケットの汎用 select2 ではない。次が教材の全体である。

```nk
{{#include ../examples/select-demo.nk}}
```

この例では `SelectStep::Left/Right` の payload `TestWinner` から、`winner(&w)` で結果を観測し、`residual(w)` で元の winner を消費して残余の所有者を受け取る。`NeedWait` と `Refused` はまだ存続する Pair を返すので、両側の終了処理が必要になる。

`stop` は停止要求だけを送る。テストでは `test_terminal` が本当の worker 終端までを調整し、その後 `observe` を経て `take` が結果と責任を回収する。この観測をすっ飛ばすと、実行時に不正な owner role／未解決操作として拒否される。終了済み・未完・拒否を一緒くたにしてはいけない。取得補助関数の再試行は正常な有限 fixture を見せるための簡略化であり、汎用エラー処理や有用なバックオフの例ではない。

```sh
"$RUN" book/examples/select-demo.nk --codrive-test --codrive-wake left --fuel 1000000
# 1042
"$RUN" book/examples/select-demo.nk --codrive-test --codrive-wake right --fuel 1000000
# 1099
```

テスト用の host controller が待機登録後に指定した側を解放する。返却された値1000はこの例で取消を表すコードで、実際の勝者42または99との和が stdout に表示される。stderr のレポートには、両回とも `workers_started: 2`、`registrations: 1`、`guest_resume_calls: 1`、`stop_requests: 1`、`settled: 2` が記録される。勝者だけ得て残余を失ったことにしていない。

## 12.3 左が明らかに Ready ならどうなるか

次のコマンドは別コピーの `true,42` を `false,42` に変え、左の操作が確実な ColdReady になる場合を実際に調べる。さらに `async_save`、`async_restore`、`async_state_transition` の不在を要求する。テストホストの未確定な外部効果があるので `no_suspend` や `no_alloc` の全面的不在を勝手に要求できるという意味ではない。

```sh
out=$(mktemp -d)
sed 's/true,42/false,42/;s/^async fn main/#[require(async_save,async_restore,async_state_transition)]\nasync fn main/' \
  book/examples/select-demo.nk > "$out/ready.nk"
"$RUN" "$out/ready.nk" --codrive-test --codrive-wake right \
  --optimization-report --emit-wasm "$out/ready.wasm" --fuel 1000000
"$RUN" book/examples/select-demo.nk --codrive-test --codrive-wake right \
  --emit-wasm "$out/pending.wasm" --fuel 1000000
wc -c "$out/ready.wasm" "$out/pending.wasm"
wasm-tools print "$out/ready.wasm" | grep '(export'
wasm-tools print "$out/pending.wasm" | grep -E '\(export|pair_wait_async'
```

基準コミットの実測：Ready 2309バイト（結果1042、worker/登録/guest resume は0）、Pending 2480バイト（結果1099、実resumeあり）。前者では `pair_wait_async` import と `__natk_resume` export が物理的に存在しない。3件の指定した hard proof は Verified になった。後者では両方が存在する。選択に必要な外部効果や Refused の可能性を捨てず、消せる形式だけを消している。証拠を確認するのが大事で、サイズだけで最適化の正当性を判断しない。

**演習 12：** Pending 版の `settle_winner` から `settle_op(loser)` を外し、残余を未解決のままにしたらどうなるか確認する。Ready 版の3種類の hard proof を Pending 版にも付け、なぜ拒否されるか調べる。
