#!/usr/bin/env bash
# Explicit verified native compiler command only; no Rust fallback.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${NATK_NATIVE_SOURCE_READ_COMMAND:?set exact independently validated native compiler P2 command}"
: "${NATK_RUST_CLI:?set independently built Rust CLI for Core comparison}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/files" "$work/empty" "$work/missing" "$work/link" "$work/dir/chosen.txt" "$work/fifo"
printf abcdefghi > "$work/files/chosen.txt"
touch "$work/empty/chosen.txt"
ln -s "$work/files/chosen.txt" "$work/link/chosen.txt"
mkfifo "$work/fifo/chosen.txt"
compile_native() {
    local source="$1" profile="$2" out="$3" publication="$4"
    python3 - "$source" "$profile" "$publication" > "$out.nkb" <<'PY'
import sys
from pathlib import Path
from tools.bundle_bootstrap import frame
units=[('@core-'+sys.argv[2],sys.argv[1]),('alloc::words','library/alloc/words.nk'),('std::fs::source','library/std/fs/source.nk')]
if sys.argv[3]=='yes': units.append(('alloc::publish','library/alloc/publish.nk'))
import sys
sys.stdout.buffer.write(b''.join(frame(n,Path(p).read_bytes()) for n,p in [units[0],*sorted(units[1:])]))
PY
    wasmtime run "$NATK_NATIVE_SOURCE_READ_COMMAND" < "$out.nkb" > "$out"
    wasm-tools validate "$out"
}
package() {
    python3 tools/package_native_source_p2.py "$1" "$2" --alias "${3:-main.nk}" --basename chosen.txt --mount /source --arena-words "${4:-4}" --block-slots 1
}
value() {
    local expected="$1"; shift
    local actual
    actual="$(timeout 10 wasmtime run "$@")"
    test "$actual" = "$expected" || { echo "expected $expected got $actual"; exit 1; }
}
for profile in release debug; do
    compile_native examples/codes/source-read.nk "$profile" "$work/$profile.raw.wasm" no
    package "$work/$profile.raw.wasm" "$work/$profile.wasm"
    wasm-tools validate "$work/$profile.wasm"
    value 909 --dir "$work/files::/source" "$work/$profile.wasm"
    value 0 --dir "$work/empty::/source" "$work/$profile.wasm"
    value 1301 "$work/$profile.wasm"
    value 1301 --dir "$work/files::/wrong" "$work/$profile.wasm"
    value 1301 --dir "$work/files::/source" --dir "$work/files::/other" "$work/$profile.wasm"
    for d in missing link dir fifo; do value 1301 --dir "$work/$d::/source" "$work/$profile.wasm"; done
    package "$work/$profile.raw.wasm" "$work/$profile.wrong-alias.wasm" unrelated
    value 1301 --dir "$work/files::/source" "$work/$profile.wrong-alias.wasm"
    package "$work/$profile.raw.wasm" "$work/$profile.refused.wasm" main.nk 3
    value 1401 --dir "$work/files::/source" "$work/$profile.refused.wasm"
    "$NATK_RUST_CLI" run examples/codes/source-read.nk --profile "$profile" --source-file main.nk "$work/files/chosen.txt" --arena-words 4 > "$work/core.$profile"
    printf '909\n' | cmp - "$work/core.$profile"
    compile_native runtime/native-source-p2/capacity.nk "$profile" "$work/$profile.capacity.raw.wasm" yes
    package "$work/$profile.capacity.raw.wasm" "$work/$profile.capacity.wasm" main.nk 3
    wasmtime run --dir "$work/files::/source" "$work/$profile.capacity.wasm" > "$work/p2.$profile"
    printf Zab | cmp - "$work/p2.$profile"
    "$NATK_RUST_CLI" run runtime/native-source-p2/capacity.nk --profile "$profile" --source-file main.nk "$work/files/chosen.txt" --arena-words 3 --output-file "$work/core-output.$profile" >/dev/null
    cmp "$work/core-output.$profile" "$work/p2.$profile"
    if wasmtime run "$work/$profile.capacity.wasm" > "$work/no-output" 2>/dev/null; then exit 1; fi
    test ! -s "$work/no-output"
    if wasmtime run --dir "$work/files::/source" "$work/$profile.capacity.wasm" >/dev/full 2>/dev/null; then exit 1; fi
done
# Existing Core artifact bytes are embedded, not recompiled by packager.
python3 - "$work/release.wasm" "$work/release.raw.wasm" <<'PY'
import sys
from pathlib import Path
sys.path.insert(0,"tools")
from package_native_compiler_p2 import sections
b=Path(sys.argv[1]).read_bytes()
mods=[data for tag,raw,data in sections(b) if tag==1]
assert len(mods)==4 and mods[2]==Path(sys.argv[2]).read_bytes()
PY
wasm-tools print "$work/release.wasm" > "$work/result.wat"
grep -q '(memory .*1 1)' "$work/result.wat"
! grep -q 'memory.grow' "$work/result.wat"
wasm-tools component wit "$work/release.wasm" > "$work/result.wit"
grep -q 'read: func(length: u64, offset: u64)' "$work/result.wit"
grep -q 'stat-at: func' "$work/result.wit"
! grep -q '^  import natk\.' "$work/result.wit"
test "$(cat "$work/files/chosen.txt")" = abcdefghi
if package "$work/release.raw.wasm" "$work/release.wasm"; then exit 1; fi
if package "$work/release.raw.wasm" "$work/unsafe.wasm" '../bad'; then exit 1; fi
test ! -e "$work/unsafe.wasm"
for option in '--basename ../bad' '--mount /a/b' '--arena-words 0' '--block-slots 0'; do
    read -r flag arg <<<"$option"
    if python3 tools/package_native_source_p2.py "$work/release.raw.wasm" "$work/unsafe.wasm" --alias main.nk --basename chosen.txt --mount /source --arena-words 4 --block-slots 1 "$flag" "$arg"; then exit 1; fi
    test ! -e "$work/unsafe.wasm"
done
echo SOURCE_P2_TEST_OK
