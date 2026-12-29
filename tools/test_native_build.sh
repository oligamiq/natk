#!/usr/bin/env bash
# Tests use explicit prepared fixtures from native-source-multi-p2/test_framing.py.
set -euo pipefail
if (( $# != 5 )); then
    echo "Usage: $0 COMPILER SMALL_FIXTURE TREE_FIXTURE REPOSITORY NEW_TEST_DIR" >&2
    exit 2
fi
compiler=$1
small=$2
tree=$3
repo=$4
out=$5
mkdir -- "$out"
root="$(cd -- "$(dirname -- "$0")/.." && pwd)"
launch="$root/tools/native_build.sh"
small_inputs="$(dirname -- "$small")/small-inputs"
small_args=(--framer "$small/framer.p2.wasm" --compiler "$compiler" --dir "$small::/manifest" --dir "$small_inputs/root::/m01" --dir "$small_inputs/modules::/m02")
"$launch" "${small_args[@]}" --output "$out/small.wasm"
cmp "$small/program.wasm" "$out/small.wasm"
test "$(wasmtime run "$out/small.wasm")" = 42
if "$launch" --framer "$small/framer.p2.wasm" --compiler "$compiler" --output "$out/missing.wasm" --dir "$small::/manifest"; then exit 1; fi
test ! -e "$out/missing.wasm"
printf 'existing artifact\n' > "$out/existing.wasm"
if "$launch" "${small_args[@]}" --output "$out/existing.wasm"; then exit 1; fi
printf 'existing artifact\n' | cmp - "$out/existing.wasm"
ln -s "$out/existing.wasm" "$out/link.wasm"
if "$launch" "${small_args[@]}" --output "$out/link.wasm"; then exit 1; fi
test -L "$out/link.wasm"
printf 'existing artifact\n' | cmp - "$out/existing.wasm"

# Framing succeeds, but the syntax-invalid source must not publish an artifact.
mkdir -- "$out/bad-meta" "$out/bad-root" "$out/bad-modules"
cp -- "$small/manifest" "$out/bad-meta/manifest"
cp -- "$small_inputs/root/main.nk" "$out/bad-root/main.nk"
cp -- "$small_inputs/modules/alpha.nk" "$out/bad-modules/alpha.nk"
tr '[:alnum:]' '?' < "$small_inputs/modules/beta.nk" > "$out/bad-modules/beta.nk"
if "$launch" --framer "$small/framer.p2.wasm" --compiler "$compiler" --output "$out/bad.wasm" --dir "$out/bad-meta::/manifest" --dir "$out/bad-root::/m01" --dir "$out/bad-modules::/m02"; then exit 1; fi
test ! -e "$out/bad.wasm"
# Actual complete existing compiler source tree through the same launcher.
"$launch" --framer "$tree/framer.p2.wasm" --compiler "$compiler" --output "$out/compiler.wasm" \
    --dir "$tree::/manifest" --dir "$repo/examples/codes::/m01" --dir "$repo/library/alloc::/m02" --dir "$repo/bootstrap::/m03" --dir "$repo/library/std/io::/m04"
cmp "$tree/recompiled.raw.wasm" "$out/compiler.wasm"
test -z "$(find "$out" -maxdepth 1 -name '.natk-native-build.*' -print)"
echo NATIVE_BUILD_LAUNCHER_OK
