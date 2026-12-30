#!/usr/bin/env bash
# Build the browser compiler from the exact isolated source snapshot.
# CI consumes the trusted fixed-point evidence only after independent smoke.
set -euo pipefail
[[ $# == 3 ]] || { echo "Usage: $0 SNAPSHOT_DIRECTORY RUN_EXAMPLE NEW_EVIDENCE" >&2; exit 2; }
snapshot=$(realpath "$1")
runner=$(realpath "$2")
[[ -x "$runner" ]] || { echo "Missing Stage0 runner" >&2; exit 1; }
revision=$(sed -n 's/^Compiler: //p' "$snapshot/SNAPSHOT.txt")
[[ "$revision" =~ ^[0-9a-f]{40}$ ]]
[[ "$revision" == "$(sed -n 's/^Book: //p' "$snapshot/SNAPSHOT.txt")" ]]
mkdir -- "$3"
out=$(realpath "$3")
cd "$snapshot/source"
python3 tools/bundle_bootstrap.py "$out/compiler.nkb"
args=()
for file in bootstrap/*.nk; do args+=(--module "bootstrap::$(basename "$file" .nk)" "$file"); done
budget=8388608
fuel=60000000000
"$runner" examples/codes/bootstrap-compile-bundle.nk "${args[@]}" \
  --emit-wasm "$out/stage0-built-compiler.wasm" --input-file "$out/compiler.nkb" \
  --arena-words "$budget" --fuel "$fuel" --output-file "$out/stage1.wasm"
wasm-tools validate "$out/stage1.wasm"
for n in 2 3; do
  "$runner" --run-wasm "$out/stage$((n-1)).wasm" --input-file "$out/compiler.nkb" \
    --arena-words "$budget" --fuel "$fuel" --output-file "$out/stage$n.wasm"
  wasm-tools validate "$out/stage$n.wasm"
  cmp "$out/stage1.wasm" "$out/stage$n.wasm"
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
