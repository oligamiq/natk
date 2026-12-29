#!/usr/bin/env bash
set -euo pipefail
if [[ $# != 3 ]]; then echo 'usage: test.sh TRUSTED_CORE_COMPILER TRUSTED_P2_COMPILER NEW_DIR' >&2; exit 2; fi
core=$(realpath "$1"); compiler=$(realpath "$2"); d="$3"; mkdir -- "$d"; d=$(realpath "$d")
root=$(cd "$(dirname "$0")/../.." && pwd)
# The source compiler sees the exact proposed module API. Missing production
# source is an explicit first native RED, not a substituted packager.
python3 "$root/tools/bundle_bootstrap.py" "$d/packager.nkb" --source "$root/tooling/native-p2-packager/main.nk" \
 --module native_p2::template "$root/tooling/native-p2-packager/template.nk" --module native_p2::verify "$root/tooling/native-p2-packager/verify.nk" \
 --module bootstrap::wasm_writer "$root/bootstrap/wasm_writer.nk" --module bootstrap::wasi_adapter_support "$root/bootstrap/wasi_adapter_support.nk" \
 --module alloc::words "$root/library/alloc/words.nk" --module alloc::publish "$root/library/alloc/publish.nk" --module alloc::diagnostics "$root/library/alloc/diagnostics.nk" --module std::io::input "$root/library/std/io/input.nk"
wasmtime run "$compiler" <"$d/packager.nkb" >"$d/packager.core.wasm"
wasm-tools validate "$d/packager.core.wasm"
python3 "$root/tools/package_native_compiler_p2.py" "$d/packager.core.wasm" "$d/packager.wasm" --input-bytes 2097152 --arena-words 2097152 --block-slots 32
{ printf '4096\n131072\n32\n'; cat "$core"; } >"$d/request"
wasmtime run "$d/packager.wasm" <"$d/request" >"$d/native-package.wasm"
python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/reference.wasm" --input-bytes 4096 --arena-words 131072 --block-slots 32
cmp "$d/native-package.wasm" "$d/reference.wasm"
wasm-tools validate "$d/native-package.wasm"
# Actual generated packager output across LEB size boundaries and full bounds.
for spec in '1 1 1' '63 63 63' '64 64 64' '127 128 128' '2097152 8388608 64' '67108864 8388608 65536'; do
    read -r input words slots <<<"$spec"
    label="$input-$words-$slots"
    { printf '%s\n%s\n%s\n' "$input" "$words" "$slots"; cat "$core"; } >"$d/$label.request"
    wasmtime run "$d/packager.wasm" <"$d/$label.request" >"$d/$label.native.wasm"
    python3 "$root/tools/package_native_compiler_p2.py" "$core" "$d/$label.reference.wasm" --input-bytes "$input" --arena-words "$words" --block-slots "$slots"
    cmp "$d/$label.native.wasm" "$d/$label.reference.wasm"
    wasm-tools validate "$d/$label.native.wasm"
    echo "native packaging exact reference $label"
done
# Packer packages itself; this second wrapper is identical to the one-time
# Python bootstrap. Use that native-produced wrapper thereafter.
{ printf '2097152\n2097152\n32\n'; cat "$d/packager.core.wasm"; } >"$d/self.request"
wasmtime run "$d/packager.wasm" <"$d/self.request" >"$d/packager.self.wasm"
cmp "$d/packager.wasm" "$d/packager.self.wasm"
wasm-tools validate "$d/packager.self.wasm"
wasmtime run "$d/packager.self.wasm" <"$d/2097152-8388608-64.request" >"$d/compiler.from-self-packager.wasm"
cmp "$d/2097152-8388608-64.native.wasm" "$d/compiler.from-self-packager.wasm"
# Native-packaged compiler actually compiles the same native packager source.
wasmtime run "$d/compiler.from-self-packager.wasm" <"$d/packager.nkb" >"$d/packager.recompiled.core.wasm"
cmp "$d/packager.core.wasm" "$d/packager.recompiled.core.wasm"
source='fn main()->u64{42}'
printf '\n%s\n%s\n@\n' "${#source}" "$source" >"$d/small.nkb"
wasmtime run "$d/compiler.from-self-packager.wasm" <"$d/small.nkb" >"$d/small.wasm"
wasmtime run "$compiler" <"$d/small.nkb" >"$d/small.expected.wasm"
cmp "$d/small.wasm" "$d/small.expected.wasm"
wasm-tools validate "$d/small.wasm"
test "$(wasmtime run "$d/small.wasm")" = 42
# Structure corruption cases deliberately use test inputs outside the trusted
# raw contract. Full arbitrary code-body instruction validation is not claimed.
python3 - "$root" "$core" "$d" <<'PY'
import runpy, sys
from pathlib import Path
p=runpy.run_path(str(Path(sys.argv[1])/'tools/package_native_compiler_p2.py'))
raw=Path(sys.argv[2]).read_bytes(); d=Path(sys.argv[3]); head=b'4096\n131072\n32\n'
for name, data in [('zero', b'0\n1\n1\n'+raw),('input-max',b'67108865\n1\n1\n'+raw),('words-max',b'1\n8388609\n1\n'+raw),('slots-max',b'1\n1\n65537\n'+raw),('malformed',b'1\nxyz\n1\n'+raw),('truncated',head+raw[:-1]),('bad-magic',head+b'X'+raw[1:]),('extra-section',head+raw+b'\x00\x00'),('duplicate-import',head+raw.replace(b'block_get',b'block_len',1))]:
    (d/(name+'.bad')).write_bytes(data)
# Change an imported function's type index to the zero-argument provider-open
# type, preserving its encoded width in the real raw input.
imports=next(payload for tag,_,payload in p['sections'](raw) if tag==2)
count,pos=p['read_leb'](imports,0); entries=[]
for _ in range(count):
    mod,pos=p['name'](imports,pos); name,pos=p['name'](imports,pos); assert imports[pos]==0
    start=pos+1; typ,pos=p['read_leb'](imports,start); entries.append((name,start,pos,typ))
wrong=next(x for x in entries if x[0]=='provider_open')[3]
name,start,end,typ=next(x for x in entries if x[0]=='block_alloc'); repl=p['leb'](wrong)
assert len(repl)==end-start and wrong!=typ
mutated=imports[:start]+repl+imports[end:]
(d/'wrong-signature.bad').write_bytes(head+raw.replace(imports,mutated,1))
# Rewrite section payloads structurally, preserving the outer length prefix.
def replace_payload(tag,new):
    return raw[:8]+b''.join(bytes([k])+p['leb'](len(new))+new if k==tag else encoded for k,encoded,_ in p['sections'](raw))
for tag,label in ((1,'type-count'),(2,'import-count'),(3,'function-count'),(10,'code-count')):
    payload=next(payload for k,_,payload in p['sections'](raw) if k==tag)
    count,end=p['read_leb'](payload,0)
    (d/(label+'.bad')).write_bytes(head+replace_payload(tag,p['leb'](count+1)+payload[end:]))
exports=next(payload for k,_,payload in p['sections'](raw) if k==7)
(d/'wrong-entry.bad').write_bytes(head+replace_payload(7,exports.replace(b'_start',b'_other')))
count,pos=p['read_leb'](exports,0); name,pos=p['name'](exports,pos); assert exports[pos]==0
(d/'imported-entry.bad').write_bytes(head+replace_payload(7,exports[:pos+1]+p['leb'](0)))
# An additional memory section would violate the exact trusted Core layout.
with_memory=raw[:8]+b''.join(encoded+(b'\x05\x03\x01\x00\x01' if k==3 else b'') for k,encoded,_ in p['sections'](raw))
(d/'guest-memory.bad').write_bytes(head+with_memory)
PY
for request in "$d"/*.bad; do
    if wasmtime run "$d/packager.self.wasm" <"$request" >"$request.wasm" 2>"$request.stderr"; then echo "unexpected success: $request" >&2; exit 1; fi
    test ! -s "$request.wasm"; test -s "$request.stderr"
    echo "native rejected $(basename "$request"): $(head -1 "$request.stderr")"
done
python3 "$root/tools/package_native_compiler_p2.py" "$d/packager.core.wasm" "$d/tiny-packager.wasm" --input-bytes 2097152 --arena-words 1 --block-slots 1
if wasmtime run "$d/tiny-packager.wasm" <"$d/request" >"$d/refused.wasm" 2>"$d/refused.stderr"; then exit 1; fi
test ! -s "$d/refused.wasm"; grep -q '^41$' "$d/refused.stderr"
# The native packer requests exactly the actual serialized result length.
# One explicit slot with exactly enough words succeeds; one fewer refuses.
result_words=$(wc -c <"$d/reference.wasm")
python3 "$root/tools/package_native_compiler_p2.py" "$d/packager.core.wasm" "$d/exact-arena.wasm" --input-bytes 2097152 --arena-words "$result_words" --block-slots 1
wasmtime run "$d/exact-arena.wasm" <"$d/request" >"$d/exact-arena-output.wasm"
cmp "$d/reference.wasm" "$d/exact-arena-output.wasm"
python3 "$root/tools/package_native_compiler_p2.py" "$d/packager.core.wasm" "$d/short-arena.wasm" --input-bytes 2097152 --arena-words "$((result_words-1))" --block-slots 1
if wasmtime run "$d/short-arena.wasm" <"$d/request" >"$d/short-arena-output.wasm" 2>"$d/short-arena.stderr"; then exit 1; fi
test ! -s "$d/short-arena-output.wasm"; grep -q '^41$' "$d/short-arena.stderr"
# Raw component import/section contract is preserved in the generated bytes.
wasm-tools component wit "$d/compiler.from-self-packager.wasm" >"$d/compiler.wit"
test "$(grep -c '^  import wasi:' "$d/compiler.wit")" = 5
grep -q 'export wasi:cli/run@0.2.12;' "$d/compiler.wit"
! grep -q 'natk\.' "$d/compiler.wit"
echo NATIVE_P2_PACKAGER_TESTS_DONE
