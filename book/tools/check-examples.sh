#!/bin/sh
# Verify tutorial artifacts through the tracked Stage0 example runner.
set -eu
if [ "$#" -ne 1 ]; then
  printf 'Usage: %s PATH_TO_RUN_EXAMPLE\n' "$0" >&2
  exit 2
fi
run=$(realpath "$1")
test -x "$run"
cd "$(dirname -- "$0")/../.."
for tool in wasm-tools wasmtime; do command -v "$tool" >/dev/null; done
out=$(mktemp -d "${TMPDIR:-/tmp}/natk-book.XXXXXX")
# Do not delete evidence even on failure; all files are in this new directory.
printf 'Evidence: %s\n' "$out"
passed=0
pass() { passed=$((passed+1)); printf 'PASS %s\n' "$1"; }
value() {
  name=$1; expect=$2; shift 2
  "$run" "$@" > "$out/$name.stdout" 2> "$out/$name.stderr"
  printf '%s\n' "$expect" > "$out/$name.expected"
  cmp "$out/$name.expected" "$out/$name.stdout"
  pass "$name"
}
fail() {
  name=$1; pattern=$2; shift 2
  if "$run" "$@" > "$out/$name.stdout" 2> "$out/$name.stderr"; then
    printf 'Unexpected success: %s\n' "$name" >&2
    exit 1
  fi
  grep -F "$pattern" "$out/$name.stderr" >/dev/null
  pass "$name (expected rejection)"
}
value return 42 book/examples/return-value.nk
value variables 8 book/examples/variables.nk
value functions 25 book/examples/functions.nk
value exercise_sum 36 book/examples/solution-sum.nk
value sieve 2891462833508853932 examples/codes/sieve-of-eratosthenes.nk
value sieve_basic 2891462833508853932 book/examples/sieve-basic.nk
value enum_basic 43 book/examples/enum-basic.nk
value result_explicit 7 book/examples/result-explicit.nk
value product 7 examples/codes/product.nk
value result 43 examples/codes/result.nk
value result_error 7 book/examples/result-error.nk
value ownership 84 examples/codes/ownership.nk
value module 36 book/examples/module-main.nk --module tutorial::math book/examples/module-math.nk
value ready 42 examples/codes/async-ready.nk
value pending 42 examples/codes/async-pending.nk
value pending_non_tail 17 examples/codes/async-pending-non-tail.nk
value optimization 2049 examples/codes/optimization.nk --optimization-report
grep -F 'computation Retained' "$out/optimization.stderr" >/dev/null
value inline_async 4 examples/codes/async-inline-proof.nk --optimization-report
grep -F 'async_save Retained' "$out/inline_async.stderr" >/dev/null
value storage 33 examples/codes/storage.nk --arena-words 8
value storage_budget 1001 examples/codes/storage.nk --arena-words 2
printf ABC > "$out/input.txt"
value checksum 198 examples/codes/input-checksum.nk --input-file "$out/input.txt"
value publication 0 examples/codes/publish-bytes.nk --arena-words 4 --output-file "$out/artifact.bin"
printf NATK > "$out/expect.bin"; cmp "$out/expect.bin" "$out/artifact.bin"; pass publication_bytes
"$run" examples/codes/string.nk > "$out/string.stdout"
printf '竹\nHello!\n' > "$out/string.expected"; cmp "$out/string.expected" "$out/string.stdout"; pass string_utf8
fail bad_type 'expected U64, found Bool' book/examples/negative-type.nk
fail bad_owner 'use of moved or currently transferred owner' book/examples/negative-owner.nk
fail bad_require 'optimization requirement no_suspend: retained' book/examples/negative-require.nk
fail overflow 'unreachable' book/examples/negative-overflow.nk
fail missing_module 'unknown imported module path' book/examples/module-main.nk
sed 's/let mut count/let count/' book/examples/variables.nk > "$out/immutable.nk"
fail immutable 'assignment to immutable binding' "$out/immutable.nk"
sed 's/expect_eliminated/require_eliminated/' examples/codes/optimization.nk > "$out/hard.nk"
fail hard_computation 'optimization requirement computation: retained' "$out/hard.nk"
value select_left 1042 book/examples/select-demo.nk --codrive-test --codrive-wake left --fuel 1000000
value select_right 1099 book/examples/select-demo.nk --codrive-test --codrive-wake right --emit-wasm "$out/pending.wasm" --fuel 1000000
for side in left right; do
  for count in 'workers_started: 2' 'registrations: 1' 'guest_resume_calls: 1' 'stop_requests: 1' 'settled: 2'; do
    grep -F "$count" "$out/select_$side.stderr" >/dev/null
  done
done
pass select_counts
sed 's/true,42/false,42/;s/^async fn main/#[require(async_save,async_restore,async_state_transition)]\nasync fn main/' book/examples/select-demo.nk > "$out/select-ready.nk"
value select_ready 1042 "$out/select-ready.nk" --codrive-test --codrive-wake right --optimization-report --emit-wasm "$out/ready.wasm" --fuel 1000000
for prop in async_save async_restore async_state_transition; do grep -F "$prop Verified" "$out/select_ready.stderr" >/dev/null; done
for count in 'workers_started: 0' 'registrations: 0' 'guest_resume_calls: 0'; do grep -F "$count" "$out/select_ready.stderr" >/dev/null; done
for a in ready pending; do wasm-tools validate "$out/$a.wasm"; wasm-tools print "$out/$a.wasm" > "$out/$a.wat"; done
if grep -E 'pair_wait_async|__natk_resume' "$out/ready.wat"; then exit 1; fi
grep -F 'pair_wait_async' "$out/pending.wat" >/dev/null
grep -F '__natk_resume' "$out/pending.wat" >/dev/null
pass select_final_artifact
sed 's/return selected+settle_op(loser);/return selected;/' book/examples/select-demo.nk > "$out/lost.nk"
fail lost_residual 'live nonCopy owner with MustSettle task obligation' "$out/lost.nk" --codrive-test --codrive-wake left --fuel 1000000
sed 's/^async fn main/#[require(async_save,async_restore,async_state_transition)]\nasync fn main/' book/examples/select-demo.nk > "$out/pending-required.nk"
fail pending_hard 'optimization requirement async_save: retained' "$out/pending-required.nk" --codrive-test --codrive-wake left --fuel 1000000
printf 'Hello, world!\n' > "$out/hello.expected"
"$run" examples/codes/hello-world.nk --emit-wasm "$out/core.wasm" > "$out/core.stdout"
wasm-tools validate "$out/core.wasm"; cmp "$out/hello.expected" "$out/core.stdout"; pass core_stdout
mkdir "$out/core-files"
"$run" examples/codes/hello-file.nk --file-dir "$out/core-files"
cmp "$out/hello.expected" "$out/core-files/output.txt"; pass core_file
fail duplicate_file 'I/O error kind=1, written=0' examples/codes/hello-file.nk --file-dir "$out/core-files"
cmp "$out/hello.expected" "$out/core-files/output.txt"; pass existing_file_preserved
for target in wasi-p1 wasi-p2 wasi-p3; do
  "$run" examples/codes/hello-world.nk --target "$target" --emit-wasm "$out/$target.wasm"
  wasm-tools validate "$out/$target.wasm"
  wasmtime run "$out/$target.wasm" > "$out/$target.stdout"
  cmp "$out/hello.expected" "$out/$target.stdout"; pass "$target stdout"
  "$run" examples/codes/hello-file.nk --target "$target" --emit-wasm "$out/file-$target.wasm"
  wasm-tools validate "$out/file-$target.wasm"
  mkdir "$out/$target-files"
  wasmtime run --dir "$out/$target-files" "$out/file-$target.wasm"
  cmp "$out/hello.expected" "$out/$target-files/output.txt"; pass "$target file"
done
"$run" book/examples/return-value.nk --emit-wasm "$out/value.wasm" > "$out/value.stdout"
wasm-tools validate "$out/value.wasm"
wasmtime run "$out/value.wasm" > "$out/wasmtime-value.stdout" 2> "$out/wasmtime-value.stderr"
cmp "$out/value.stdout" "$out/wasmtime-value.stdout"; pass native_default_run
printf '%s\n' "Tutorial verification: $passed cases passed; 0 failed"
wc -c "$out/core.wasm" "$out"/wasi-*.wasm "$out/ready.wasm" "$out/pending.wasm"
