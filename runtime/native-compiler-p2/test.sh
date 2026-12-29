#!/usr/bin/env bash
set -euo pipefail
if [[ $# != 3 ]]; then echo 'usage: test.sh CORE_COMPILER TRUSTED_RUNNER NEW_DIRECTORY' >&2; exit 2; fi
core=$(realpath "$1"); runner=$(realpath "$2"); d="$3"
mkdir -- "$d"; d=$(realpath "$d")
root=$(cd "$(dirname "$0")/../.." && pwd)
source='fn main()->u64{42}'
printf '\n%s\n%s\n@\n' "${#source}" "$source" > "$d/small.nkb"
"$runner" --run-wasm "$core" --input-file "$d/small.nkb" --arena-words 131072 --fuel 500000000 --output-file "$d/expected.wasm"
python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/compiler.wasm" --input-bytes 4096 --arena-words 131072 --block-slots 32
wasm-tools validate "$d/compiler.wasm"
wasmtime run "$d/compiler.wasm" <"$d/small.nkb" >"$d/actual.wasm"
cmp "$d/expected.wasm" "$d/actual.wasm"
wasm-tools validate "$d/actual.wasm"
test "$(wasmtime run "$d/actual.wasm")" = 42
# Exact raw Core bytes remain nested in the command, with only standard WASI
# imports at the component boundary. Verify actual input framing and limits.
python3 - "$root" "$core" "$d/compiler.wasm" <<'PY'
import runpy, sys
from pathlib import Path
p = runpy.run_path(str(Path(sys.argv[1]) / 'tools/package_native_compiler_p2.py'))
raw = Path(sys.argv[2]).read_bytes()
component = Path(sys.argv[3]).read_bytes()
mods = [payload for tag, _, payload in p['sections'](component) if tag == 1]
assert len(mods) == 4 and mods[2] == raw
p['check_core'](mods[2])
# Fixed adapter memory minimum/maximum, independent of compiler's strict Core.
mem = [payload for tag, _, payload in p['sections'](mods[0]) if tag == 5]
assert len(mem) == 1 and mem[0] == b'\x01\x01\x11\x11'
PY
wasm-tools component wit "$d/compiler.wasm" >"$d/compiler.wit"
grep -q 'export wasi:cli/run@0.2.12;' "$d/compiler.wit"
test "$(grep -c '^  import wasi:' "$d/compiler.wit")" = 5
! grep -q 'natk\.' "$d/compiler.wit"
wasm-tools print "$d/compiler.wasm" >"$d/compiler.wat"
! grep -q 'memory.grow' "$d/compiler.wat"

fail() {
    local component=$1 input=$2 output=$3 error=$4
    if wasmtime run "$component" <"$input" >"$output" 2>"$error"; then echo "unexpected success: $input" >&2; exit 1; fi
    test ! -s "$output"; test -s "$error"
}
frame() { printf '\n%s\n%s\n@\n' "${#1}" "$1"; }
frame 'fn main()->u64{return false;}' >"$d/invalid.nkb"
fail "$d/compiler.wasm" "$d/invalid.nkb" "$d/invalid.wasm" "$d/invalid.stderr"
printf 'invalid framing' >"$d/malformed.nkb"
fail "$d/compiler.wasm" "$d/malformed.nkb" "$d/malformed.wasm" "$d/malformed.stderr"
frame '#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}' >"$d/warning.nkb"
"$runner" --run-wasm "$core" --input-file "$d/warning.nkb" --arena-words 131072 --fuel 500000000 --output-file "$d/warning.expected.wasm"
wasmtime run "$d/compiler.wasm" <"$d/warning.nkb" >"$d/warning.wasm" 2>"$d/warning.stderr"
cmp "$d/warning.expected.wasm" "$d/warning.wasm"
grep -Eq '^1 106 [0-9]+ [0-9]+$' "$d/warning.stderr"
frame '#[require(computation)]fn main()->u64{let mut x:u64=6;x*7}' >"$d/hard.nkb"
fail "$d/compiler.wasm" "$d/hard.nkb" "$d/hard.wasm" "$d/hard.stderr"
python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/tiny-arena.wasm" --input-bytes 4096 --arena-words 1 --block-slots 32
fail "$d/tiny-arena.wasm" "$d/small.nkb" "$d/refused.wasm" "$d/refused.stderr"
python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/tiny-slots.wasm" --input-bytes 4096 --arena-words 131072 --block-slots 1
fail "$d/tiny-slots.wasm" "$d/small.nkb" "$d/no-slots.wasm" "$d/no-slots.stderr"
python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/exact-input.wasm" --input-bytes "$(wc -c < "$d/small.nkb")" --arena-words 131072 --block-slots 32
wasmtime run "$d/exact-input.wasm" <"$d/small.nkb" >"$d/exact-output.wasm"
cmp "$d/expected.wasm" "$d/exact-output.wasm"
{ cat "$d/small.nkb"; printf 'x'; } >"$d/excess.nkb"
fail "$d/exact-input.wasm" "$d/excess.nkb" "$d/excess.wasm" "$d/excess.stderr"
grep -q 'input capacity exceeded' "$d/excess.stderr"
if [[ -e /dev/full ]]; then
    if wasmtime run "$d/compiler.wasm" <"$d/small.nkb" >/dev/full 2>"$d/transport.stderr"; then echo 'unexpected transport success' >&2; exit 1; fi
    grep -q 'artifact output transport error' "$d/transport.stderr"
fi
# Same native compiler generates existing standard I/O targets through a
# stock P2 compiler host. Source bundles explicitly include standard modules.
python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/wasi-target-compiler.wasm" --input-bytes 65536 --arena-words 262144 --block-slots 32
modules=(--module core::result "$root/library/core/result.nk" --module std::io "$root/library/std/io/mod.nk" --module std::io::stdio "$root/library/std/io/stdio.nk" --module std::io::writer "$root/library/std/io/writer.nk" --module std::io::error "$root/library/std/io/error.nk" --module std::io::buffer "$root/library/std/io/buffer.nk")
for target in wasi-p1 wasi-p2 wasi-p3; do
    for profile in release debug; do
        label="$target-$profile"
        python3 "$root/tools/bundle_bootstrap.py" "$d/$label.nkb" --source "$root/examples/codes/hello-world.nk" --target "$target" --profile "$profile" "${modules[@]}"
        "$runner" --run-wasm "$core" --input-file "$d/$label.nkb" --arena-words 262144 --fuel 500000000 --output-file "$d/$label.expected.wasm"
        wasmtime run "$d/wasi-target-compiler.wasm" <"$d/$label.nkb" >"$d/$label.wasm"
        cmp "$d/$label.expected.wasm" "$d/$label.wasm"
        wasm-tools validate "$d/$label.wasm"
        wasmtime run "$d/$label.wasm" >"$d/$label.stdout"
        printf 'Hello, world!\n' | cmp - "$d/$label.stdout"
    done
done
python3 "$root/runtime/native-compiler-p2/test_owners.py" "$d/owners"
# Packaging refuses missing explicit capacities, wrong module ABI and overwrite.
if python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/no-capacity.wasm" 2>"$d/no-capacity.stderr"; then exit 1; fi
test ! -e "$d/no-capacity.wasm"
sha256sum "$d/compiler.wasm" >"$d/compiler.before.sha"
if python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/compiler.wasm" --input-bytes 4096 --arena-words 131072 --block-slots 32 2>"$d/overwrite.stderr"; then exit 1; fi
sha256sum -c "$d/compiler.before.sha"
if python3 "$root/tools/package_native_compiler_p2.py" "$d/actual.wasm" "$d/wrong-abi.wasm" --input-bytes 4096 --arena-words 131072 --block-slots 32 2>"$d/wrong-abi.stderr"; then exit 1; fi
test ! -e "$d/wrong-abi.wasm"
echo NATIVE_P2_COMMAND_TESTS_DONE
