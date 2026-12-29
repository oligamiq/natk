#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${NATK_RUST_CLI:?set exact built Rust CLI}"
: "${NATK_NATIVE_SOURCE_READ_COMMAND:?set exact native compiler P2 command}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
printf 'use alpha::value;use beta::other;fn main()->u64{return value()+other();}\n' > "$work/main.nk"
printf 'pub fn value()->u64{return 40;}\r\n// 日本語\n' > "$work/a.nk"
printf 'pub fn other()->u64{return 2;}\n' > "$work/b.nk"
printf 'source00\t%s\t\nsource01\t%s\talpha\nsource02\t%s\tbeta\n' "$(wc -c < "$work/main.nk")" "$(wc -c < "$work/a.nk")" "$(wc -c < "$work/b.nk")" > "$work/manifest"
python3 tools/bundle_bootstrap.py "$work/reference.nkb" --source "$work/main.nk" --module alpha "$work/a.nk" --module beta "$work/b.nk"
"$NATK_RUST_CLI" run tooling/native-nkb-framer/main.nk --module bootstrap::unicode bootstrap/unicode.nk --source-file manifest "$work/manifest" --source-file source00 "$work/main.nk" --source-file source01 "$work/a.nk" --source-file source02 "$work/b.nk" --arena-words 20000 --output-file "$work/actual.nkb"
cmp "$work/reference.nkb" "$work/actual.nkb"
wasmtime run "$NATK_NATIVE_SOURCE_READ_COMMAND" < "$work/actual.nkb" > "$work/program.wasm"
wasm-tools validate "$work/program.wasm"
test "$(wasmtime run "$work/program.wasm")" = 42
echo NKB_CORE_OK
