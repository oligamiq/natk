#!/bin/sh
# Stock WASI compiler host and actual generated target acceptance.
set -eu
export LC_ALL=C
compiler="$1"
output="$2"
mkdir -p "$output"
wasm-tools validate "$compiler"
frame() { printf '\n%s\n%s\n@\n' "${#1}" "$1"; }
metadata() {
 node - "$1" "$2" "$3" "$4" <<'NODE'
const fs=require('node:fs'),assert=require('node:assert/strict');
const [file,status,target,artifact]=process.argv.slice(2);
const value=JSON.parse(fs.readFileSync(file,'utf8'));
assert.equal(value.abi_version,1);
assert.equal(value.status,status);
assert.equal(value.target,target);
assert.equal(value.artifact_bytes,fs.statSync(artifact).size);
if(status!=='ok')assert(value.diagnostics.length);
NODE
}
frame 'fn main()->u64{42}' >"$output/constant.nkb"
wasmtime run "$compiler" --target core-memoryless --no-stdlib <"$output/constant.nkb" >"$output/core.wasm" 2>"$output/core.json"
metadata "$output/core.json" ok core-memoryless "$output/core.wasm"
wasm-tools validate "$output/core.wasm"
test "$(wasmtime run "$output/core.wasm" 2>"$output/core-run.stderr")" = 42
echo 'WASI compiler host produced Core executable result 42'
source='use core::result::IoResult;use std::io::stdout;use std::io::write_all;async fn main()->IoResult{let out=stdout()?;return await write_all(out,"Hello, world!\n");}'
frame "$source" >"$output/hello.nkb"
for target in wasi-p1 wasi-p2 wasi-p3; do
 wasmtime run "$compiler" --target "$target" <"$output/hello.nkb" >"$output/$target.wasm" 2>"$output/$target.json"
 metadata "$output/$target.json" ok "$target" "$output/$target.wasm"
 wasm-tools validate "$output/$target.wasm"
 wasmtime run "$output/$target.wasm" >"$output/$target.stdout" 2>"$output/$target-run.stderr"
 printf 'Hello, world!\n' | cmp - "$output/$target.stdout"
 echo "WASI compiler host produced $target; stock Wasmtime output correct"
done
frame 'fn main()->u64{return false;}' >"$output/invalid.nkb"
status=0
wasmtime run "$compiler" <"$output/invalid.nkb" >"$output/invalid.wasm" 2>"$output/invalid.json" || status=$?
test "$status" = 1
test ! -s "$output/invalid.wasm"
metadata "$output/invalid.json" compiler-rejected core-memoryless "$output/invalid.wasm"
echo 'Invalid source: exit 1, no artifact, typed diagnostic'
sha256sum "$output/core.wasm" "$output/wasi-p1.wasm" "$output/wasi-p2.wasm" "$output/wasi-p3.wasm"
