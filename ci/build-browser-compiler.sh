#!/usr/bin/env bash
# Build the browser compiler from the exact isolated source snapshot.
# CI consumes the trusted fixed-point evidence only after independent smoke.
set -euo pipefail
[[ $# == 4 ]] || { echo "Usage: $0 SNAPSHOT_DIRECTORY STAGE0_CLI RUN_EXAMPLE NEW_EVIDENCE" >&2; exit 2; }
snapshot=$(realpath "$1")
compiler=$(realpath "$2")
runner=$(realpath "$3")
[[ -x "$compiler" && -x "$runner" ]] || { echo "Missing Stage0 compiler or Core runner" >&2; exit 1; }
revision=$(sed -n 's/^Compiler: //p' "$snapshot/SNAPSHOT.txt")
[[ "$revision" =~ ^[0-9a-f]{40}$ ]]
[[ "$revision" == "$(sed -n 's/^Book: //p' "$snapshot/SNAPSHOT.txt")" ]]
mkdir -- "$4"
out=$(realpath "$4")
cd "$snapshot/source"
python3 tools/bundle_bootstrap.py "$out/compiler.nkb"
args=()
for file in bootstrap/*.nk; do args+=(--module "bootstrap::$(basename "$file" .nk)" "$file"); done
# Build the initial Core compiler from the actual checked-out Rust CLI.
# Avoid executing the megabyte-scale bootstrap bundle with the interpreter:
# use the repository's independently validated bounded stock WASI P2 adapter.
echo "Stage0: compile current source to raw memoryless Core"
"$compiler" build examples/codes/bootstrap-compile-bundle.nk "${args[@]}" \
  --target core-memoryless --release --output "$out/stage0-built-compiler.wasm"
wasm-tools validate --features=wasm1,multi-value "$out/stage0-built-compiler.wasm"
previous="$out/stage0-built-compiler.wasm"
for n in 1 2 3; do
  echo "Stage$n: self-compile with standard WASI P2 adapter"
  command="$out/stage$((n-1))-command.wasm"
  python3 tools/package_native_compiler_p2.py "$previous" "$command" \
    --input-bytes 4194304 --arena-words 8388608 --block-slots 65536
  timeout 300s wasmtime run "$command" < "$out/compiler.nkb" > "$out/stage$n.wasm" 2>"$out/stage$n.stderr" ||
    { cat "$out/stage$n.stderr" >&2; exit 1; }
  [[ ! -s "$out/stage$n.stderr" ]] || { cat "$out/stage$n.stderr" >&2; exit 1; }
  wasm-tools validate --features=wasm1,multi-value "$out/stage$n.wasm"
  if [[ $n != 1 ]]; then cmp "$out/stage1.wasm" "$out/stage$n.wasm"; fi
  previous="$out/stage$n.wasm"
done
mkdir "$out/samples"
samples="$out/samples"
printf '%s' 'use arithmetic::square; fn main()->u64 {let mut n:u64=4;while n<8{n=n+1;}return square(n)+2;}' > "$samples/arith.nk"
printf '%s' 'pub fn square(n:u64)->u64{return n*n;}' > "$samples/arithmetic.nk"
printf '%s' '#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}' > "$samples/expect_warning.nk"
printf '%s' 'fn main()->u64{return false;}' > "$samples/invalid.nk"
python3 tools/bundle_bootstrap.py "$samples/arith.nkb" --source "$samples/arith.nk" --module arithmetic "$samples/arithmetic.nk"
for name in expect_warning invalid; do
  python3 tools/bundle_bootstrap.py "$samples/$name.nkb" --source "$samples/$name.nk"
done
for name in arith expect_warning; do
  "$runner" --run-wasm "$out/stage1.wasm" --input-file "$samples/$name.nkb" \
    --arena-words 131072 --fuel 500000000 --output-file "$samples/$name.stage1.wasm" \
    2>"$samples/$name.warnings"
  wasm-tools validate "$samples/$name.stage1.wasm"
done
[[ $(wasmtime run --invoke _start "$samples/arith.stage1.wasm") == 66 ]]
[[ $(wasmtime run --invoke _start "$samples/expect_warning.stage1.wasm") == 42 ]]
grep -F 'warning: optimization expectation computation retained' "$samples/expect_warning.warnings"
if "$runner" --run-wasm "$out/stage1.wasm" --input-file "$samples/invalid.nkb" \
   --arena-words 131072 --fuel 500000000 --output-file "$samples/invalid.stage1.wasm"; then
  echo "Invalid compiler fixture succeeded" >&2; exit 1
fi
[[ ! -e "$samples/invalid.stage1.wasm" ]]
printf '%s\n' "$revision" > "$out/source-revision.txt"
sha256sum "$out/compiler.nkb" "$out"/stage{1,2,3}.wasm "$samples"/*.stage1.wasm
echo "Verified current native fixed point and independent smoke samples: $revision"
