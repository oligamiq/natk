#!/usr/bin/env bash
# Build and verify the real Natk compiler bootstrap and byte-for-byte fixed
# point. No cached/generated compiler artifact is substituted. The only
# stage0 implementation is the existing Rust compiler; stages 1–3 execute
# the resulting Natk-written compiler bytes with explicit backing authority.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# != 1 ]]; then
    echo "usage: $0 NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi
python3 tools/generate_native_typed_contract.py --check
mkdir -- "$1"
d=$(realpath "$1")
python3 tools/bundle_bootstrap.py "$d/compiler.nkb"
cargo build --release --offline --locked -p natk-core --example run
runner=target/release/examples/run
args=()
for f in bootstrap/*.nk; do
    args+=(--module "bootstrap::$(basename "$f" .nk)" "$f")
done
budget=${NATK_BOOTSTRAP_WORDS:-8388608}
fuel=${NATK_BOOTSTRAP_FUEL:-60000000000}
"$runner" examples/codes/bootstrap-compile-bundle.nk "${args[@]}" \
    --emit-wasm "$d/stage0-built-compiler.wasm" \
    --input-file "$d/compiler.nkb" --arena-words "$budget" --fuel "$fuel" \
    --output-file "$d/stage1.wasm"
wasm-tools validate "$d/stage1.wasm"
for n in 2 3; do
    prev=$((n-1))
    "$runner" --run-wasm "$d/stage$prev.wasm" --input-file "$d/compiler.nkb" \
        --arena-words "$budget" --fuel "$fuel" --output-file "$d/stage$n.wasm"
    wasm-tools validate "$d/stage$n.wasm"
    cmp "$d/stage$prev.wasm" "$d/stage$n.wasm"
done
wc -c "$d"/stage{1,2,3}.wasm
sha256sum "$d/compiler.nkb" "$d"/stage{1,2,3}.wasm
# Independent source programs; their bytes are compiled by each generated
# compiler. The fixtures are ordinary source and the actual backing library.
python3 - "$d" <<'PY'
from pathlib import Path
import sys

p = Path(sys.argv[1]) / "samples"
p.mkdir()

def write(name, root, modules=()):
    entries = [("", root), *modules]
    out = b""
    for path, source in entries:
        if isinstance(source, str):
            source = source.encode()
        out += path.encode() + b"\n" + str(len(source)).encode() + b"\n" + source + b"\n@\n"
    (p / (name + ".nkb")).write_bytes(out)

write("arith", "use arithmetic::square; fn main()->u64 {let mut n:u64=4;while n<8{n=n+1;}return square(n)+2;}",
      [("arithmetic", "pub fn square(n:u64)->u64{return n*n;}")])
write("nominal", "#[copy] struct P{x:u64,y:u64} enum E{A(P),B}fn main()->u64{match E::A(P{x:4,y:2}){E::A(p)=>{return p.x*10+p.y;},E::B=>{return 9;},}}")
write("borrow", "#[noncopy] enum E{Owned(u64)} fn update(e:&mut E){e.payload=e.payload+1;}fn take(e:E)->u64{match e{E::Owned(v)=>{return v;},}}fn main()->u64{let mut e:E=E::Owned(9);update(&mut e);return take(e);}")
write("invalid", "fn main()->u64{return false;}")
write("ready_async", "use arithmetic::step; #[require(no_suspend,async_save,async_restore,async_state_transition)] async fn main()->u64{let a:u64=await step(38);return await step(a);}",
      [("arithmetic", "#[require(no_alloc)] pub async fn step(n:u64)->u64{return n+2;}")])
write("async_input", "use std::io::input::Open;use std::io::input::acquire;use std::io::input::length;use std::io::input::byte;use std::io::input::release;async fn take(o:Open)->u64{match o{Open::Ok(s)=>{let x:u64=length(&s)+byte(&s,0);release(s);return x;},Open::Err(e)=>{return e;},}}async fn main()->u64{let owner:Open=acquire();return await take(owner);}",
      [("std::io::input", Path("library/std/io/input.nk").read_bytes())])
write("terminal_pending", "async fn main()->u64{let mut n:u64=7;n=n+2;return await test::pending_once(n*3);}")
write("terminal_pending_tail", "async fn main()->u64{let n:u64=19;await test::pending_once(n+4)}")
write("pending_slice", "async fn main()->u64{let mut n:u64=19;let a:u64=await test::pending_once(23);n=n+a;return n;}")
write("pending_overwrite", "async fn main()->u64{let mut n:u64=19;let a:u64=await test::pending_once(23);n=a+1;return n;}")
write("pending_sequence", "async fn main()->u64{let n:u64=await test::pending_once(19);let m:u64=await test::pending_once(n+4);return n+m;}")
write("pending_sequence_tail", "async fn main()->u64{let n:u64=await test::pending_once(19);return await test::pending_once(n+23);}")
write("pending_remat", "async fn main()->u64{let base:u64=6;let keep:u64=base*7;let n=await test::pending_once(1);return keep+n;}")
write("pending_remat_sequence", "async fn main()->u64{let base:u64=7;let a=await test::pending_once(1);let keep:u64=base*6;let b=await test::pending_once(a);return keep+b;}")
write("pending_slotless", "async fn main()->u64{let x:u64=7;let y:u64=x*6;let n=await test::pending_once(1);return y|n;}")
write("pending_slotless_mixed", "async fn main()->u64{let mut flag:bool=true;let mut d:u64=8;let k:u64=32;let a=await test::pending_once(d);flag;let b=await test::pending_once(a|k);flag;return d|a|b|k;}")
write("choice_ready", "async fn main()->u64{let n=await test::pending_once(1);if n==0{return await test::pending_once(99);}else{return n+41;}}")
write("choice_pending", "async fn main()->u64{let n=await test::pending_once(1);if n==1{return await test::pending_once(n+41);}else{return 99;}}")
write("choice_both", "async fn main()->u64{let mut n:u64=1;if n==1{return await test::pending_once(42);}else{return await test::pending_once(99);}}")
write("named_tail", "async fn leaf(x:u64,b:bool)->u64{let z:u64=x+1;let checked:bool=b||((x/0)>0);return await test::pending_once(z);}async fn mid(x:u64,b:bool)->u64{return await leaf(x+1,b);}async fn main()->u64{let x:u64=40;let b:bool=true;return await mid(x,b);}")
write("named_tail_import", "use worker::work as renamed;async fn main()->u64{let x:u64=20;return await renamed(x+1);}", [("worker","pub async fn work(x:u64)->u64{return await test::pending_once(x*2);}")])
write("named_single", "async fn leaf(n:u64)->u64{let x=await test::pending_once(n);return n+x;}async fn main()->u64{return await leaf(21);}")
write("named_multi", "async fn leaf(n:u64,b:bool)->u64{let a=await test::pending_once(n);let carry:u64=a+1;let x=await test::pending_once(a);let check:bool=b&&(carry>0);return carry+x;}async fn main()->u64{return await leaf(21,true);}")
named_choice = "pub async fn step(n:u64)->u64{return await leaf(n);}async fn leaf(n:u64)->u64{let v=await test::pending_once(n);let k:u64=6;if v==1{return await test::pending_once(v+41);}else{return v+k;}}"
write("named_choice_pending", "use worker::step as run;async fn main()->u64{return await run(1);}", [("worker",named_choice)])
write("named_choice_ready", "use worker::step as run;async fn main()->u64{return await run(2);}", [("worker",named_choice)])
write("known_choice_pending", "async fn main()->u64{let k:u64=42;let r:bool=k==42;if r{return await test::pending_once(k);}else{return 1/0;}}")
write("known_choice_ready", "async fn main()->u64{let k:u64=42;let r:bool=k==42;if r{return k;}else{return await test::pending_once(99);}}")
write("known_named_ready", "async fn leaf(k:u64,flag:bool)->u64{if flag{return await test::pending_once(k);}else{return k;}}async fn main()->u64{return await leaf(42,false);}")
write("invalid_choice_dead_arm", "async fn main()->u64{if true{return await test::pending_once(42);}else{return false;}}")
write("known_resumed_ready", "async fn main()->u64{let k:u64=42;let ready:bool=true;let n=await test::pending_once(1);if ready{return k|n;}else{return await test::pending_once(99);}}")
write("known_resumed_pending", "async fn main()->u64{let k:u64=42;let ready:bool=true;let n=await test::pending_once(1);if ready{return await test::pending_once(k|n);}else{return 7;}}")
write("known_resumed_named", "async fn leaf(k:u64,ready:bool)->u64{let n=await test::pending_once(1);let a=await test::pending_once(n);if ready{return k|a;}else{return await test::pending_once(99);}}async fn main()->u64{return await leaf(42,true);}")
write("invalid_resumed_choice_dead_arm", "async fn main()->u64{let ready:bool=true;let n=await test::pending_once(1);if ready{return n;}else{return await test::pending_once(false);}}")
write("required_effect_ready", "#[require(no_alloc,no_suspend,async_save,async_restore,async_state_transition,branch)]async fn main()->u64{let k:u64=42;if true{return k;}else{return await test::pending_once(99);}}")
write("required_effect_pending", "#[require(branch,guest_memory,guest_alloc,guest_global_read,guest_global_write,dynamic_dispatch)]async fn main()->u64{if true{return await test::pending_once(42);}else{return 0;}}")
write("required_effect_resumed", "#[require(branch,guest_memory,guest_alloc)]async fn main()->u64{let k:u64=42;let ready:bool=true;let n=await test::pending_once(1);if ready{return k|n;}else{return await test::pending_once(99);}}")
write("invalid_effect_save", "#[require(async_save)]async fn main()->u64{return await test::pending_once(42);}")
write("invalid_effect_alloc", "#[require(no_alloc)]async fn main()->u64{return await test::pending_once(42);}")
write("invalid_effect_dynamic_branch", "#[require(branch)]async fn main()->u64{let mut ready:bool=true;if ready{return await test::pending_once(42);}else{return 0;}}")
write("expect_warning", "#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}")
write("expect_pending", "#[expect(no_alloc,no_suspend)]async fn main()->u64{return await test::pending_once(42);}")
write("expect_verified", "#[expect(no_alloc,no_suspend,branch)]async fn main()->u64{if true{return 42;}else{return await test::pending_once(99);}}")
write("expect_function_scope", "#[expect(computation,branch)]fn folded()->u64{6*7}#[expect(computation)]fn dynamic(x:u64)->u64{x+1}#[expect(branch)]fn forwarded(x:u64)->u64{dynamic(x)}fn main()->u64{forwarded(folded()-1)}")
write("expect_function_modules", "use z::run;use a::also;#[expect(computation)]fn main()->u64{run(also(40))}", [("z", "#[expect(computation,branch)]pub fn run(x:u64)->u64{if x==41{return x+1;}else{return 0;}}"), ("a", "#[expect(computation)]pub fn also(x:u64)->u64{x+1}")])
write("invalid_expect_function_hard", "#[expect(computation)]fn f(x:u64)->u64{x+1}#[require(computation)]fn g(x:u64)->u64{x+1}fn main()->u64{g(f(40))}")
write("invalid_expect_function_effect", "#[expect(computation)]async fn f(x:u64)->u64{return await test::pending_once(x+1);}async fn main()->u64{return await f(41);}")
write("expect_statement_scope", "#[expect(computation)]fn main()->u64{let mut x:u64=42;#[require(branch)]#[expect(computation)]let n:u64=x|0;#[expect(branch)]return n;}")
write("expect_statement_modules", "use a::f;use b::g;#[expect(computation)]fn main()->u64{#[expect(branch)]let x=g(20);#[expect(computation)]return f(x);}", [("b", "#[expect(branch)]pub fn g(x:u64)->u64{#[expect(computation)]let y=x|1;return y;}"), ("a", "#[expect(computation,branch)]pub fn f(x:u64)->u64{#[expect(branch,computation)]return x+21;}")])
write("expect_statement_verified", "fn main()->u64{#[expect(computation,branch,no_alloc,no_suspend)]let k:u64=6*7;#[expect(computation,branch)]return k;}")
write("invalid_expect_statement_nested", "fn main()->u64{if false{#[expect(computation)]let x:u64=42;}return 42;}")
write("invalid_expect_statement_hard", "fn main()->u64{let mut x:u64=41;#[expect(computation)]let y:u64=x|1;#[require(computation)]return y+1;}")
write("invalid_expect_statement_effect", "async fn main()->u64{#[expect(no_suspend)]let n=await test::pending_once(42);return n;}")
write("call_required", "fn f(x:u64)->u64{x+1}#[require(call,dynamic_dispatch)]fn main()->u64{let mut x:u64=41;x+1}")
write("expect_call_pure", "fn f(x:u64)->u64{x+1}#[expect(call,dynamic_dispatch)]fn main()->u64{#[expect(call,branch)]let n=f(41);return n;}")
write("expect_call_pending", "#[expect(call,no_alloc,no_suspend,dynamic_dispatch)]async fn main()->u64{return await test::pending_once(42);}")
write("expect_call_ready", "#[expect(call,no_alloc,no_suspend,dynamic_dispatch)]async fn main()->u64{if true{return 42;}else{return await test::pending_once(99);}}")
write("closed_call_tail", "#[require(call,computation,branch)]fn main()->u64{answer()}fn answer()->u64{6*7}")
write("closed_call_import", "use dep::answer as a;fn main()->u64{#[require(call,computation)]let n:u64=a();return n;}", [("dep","pub fn answer()->u64{return 42;}")])
write("closed_call_bool", "fn flag()->bool{(true&&false)||!false}fn main()->u64{#[require(call)]let p:bool=flag();if p{return 42;}else{return 0;}}")
write("closed_ready_tail", "#[require(call,computation,no_suspend)]async fn main()->u64{await answer()}async fn answer()->u64{6*7}")
write("closed_ready_import", "use dep::answer as a;async fn main()->u64{#[require(call,computation,no_suspend)]let n:u64=await a();return n;}", [("dep","pub async fn answer()->u64{return 42;}")])
write("closed_ready_bool", "async fn flag()->bool{(true&&false)||!false}async fn main()->u64{#[require(call,no_suspend)]let p:bool=await flag();if p{return 42;}else{return 0;}}")
write("composed_sync", "#[require(call,computation,branch)]fn main()->u64{a()*b()+0}fn a()->u64{6}fn b()->u64{return 7;}")
write("composed_ready", "#[require(call,computation,branch,no_suspend)]async fn main()->u64{(await a())*b()}async fn a()->u64{6}fn b()->u64{7}")
write("composed_known_if", "async fn flag()->bool{true}async fn main()->u64{let p:bool=await flag();#[require(call,branch)]if p{return 42;}else{return 1/0;}}")
write("expect_composed_mutable", "fn a()->u64{6}fn main()->u64{let mut n:u64=a();#[expect(computation,call)]let y:u64=n*7;return y;}")
write("invalid_composed_trap", "fn one()->u64{1}fn zero()->u64{0}#[require(computation)]fn main()->u64{one()/zero()}")
write("invalid_composed_dead", "fn flag()->bool{true}fn main()->u64{if flag(){return 42;}else{return missing;}}")
write("invalid_closed_ready_trap", "async fn trap()->u64{1/0}#[require(call)]async fn main()->u64{await trap()}")
write("invalid_closed_ready_callee", "async fn bad()->u64{true}#[require(call)]async fn main()->u64{await bad()}")
write("invalid_closed_call_trap", "fn trap()->u64{1/0}#[require(call)]fn main()->u64{trap()}")
write("invalid_closed_call_callee", "fn bad()->u64{true}#[require(call)]fn main()->u64{bad()}")
write("invalid_require_call_pending", "#[require(call)]async fn main()->u64{return await test::pending_once(42);}")
write("invalid_require_call_statement", "fn f(x:u64)->u64{x+1}fn main()->u64{#[require(call)]return f(41);}")
write("check_folded", "#[require(overflow_check,bounds_check)]fn main()->u64{6*7+1-1}")
write("check_structural", "enum E{A(u64),B}#[require(overflow_check,bounds_check)]fn main()->u64{match E::A(42){E::A(n)=>{return n;},E::B=>{return 0;},}}")
write("expect_check_overflow", "#[expect(overflow_check,bounds_check)]fn main()->u64{let mut x:u64=6;x*7}")
write("expect_check_bounds", '#[expect(overflow_check,bounds_check)]fn main()->u64{let s:str16="*";s[0]}')
write("expect_check_statements", 'fn main()->u64{let mut x:u64=40;#[expect(overflow_check,bounds_check)]let y:u64=x+2;let s:str16="*";#[expect(bounds_check,overflow_check)]let b:u64=s[0];#[expect(overflow_check,bounds_check)]return y;}')
write("expect_check_opaque", "fn id(x:u64)->u64{x}#[expect(overflow_check,bounds_check)]fn main()->u64{id(42)}")
write("invalid_check_overflow", "#[require(overflow_check)]fn main()->u64{let mut x:u64=40;x+2}")
write("invalid_check_bounds", '#[require(bounds_check)]fn main()->u64{let s:str16="*";s[0]}')
write("invalid_check_finite", "#[require(overflow_check)]async fn main()->u64{return await test::pending_once(42);}")
write("invalid_expect_hard", "#[expect(branch)]#[require(computation)]fn main()->u64{let mut x:u64=6;x*7}")
write("nominal_known_direct", "enum E{A(u64),B(u64)} #[require(branch)]fn main()->u64{match E::A(42){E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}")
write("nominal_known_alias", "enum E{A(u64),B(u64)} fn main()->u64{let v:E=E::A(42);let x:E=v;#[require(branch)]match x{E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}")
write("nominal_known_wrapper", "#[noncopy]enum E{A(u64),B(u64)} fn wrap(x:u64)->E{return E::A(x);}fn main()->u64{let v:E=wrap(42);#[require(branch)]match v{E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}")
write("invalid_nominal_dynamic", "enum E{A(u64),B(u64)} fn main()->u64{let v:E=E::A(42);let mut x:E=v;#[require(branch)]match x{E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}")
write("invalid_nominal_dead_type", "enum E{A(u64),B(u64)} fn main()->u64{let v:E=E::A(42);let x:E=v;#[require(branch)]match x{E::A(n)=>{return n;},E::B(n)=>{return false;},}}")
write("fold_ops", "#[require_eliminated(computation,branch)] fn main()->u64{2*3+36}")
write("fold_scoped", "#[require(computation,branch)] fn folded()->u64{2*3+36} fn sibling(x:u64)->u64{return x+1;} fn main()->u64{return folded();}")
write("fold_if", "#[require(branch)] fn main()->u64{let mut n:u64=1;if (true&&true)==true{n=42;}else{n=1/0;}return n;}")
write("stmt_fold", "fn main()->u64{#[require(computation,branch)]let x:u64=2*3;let mut y:u64=7;y=y+x;#[require(branch)]if true{y=42;}return y;}")
write("stmt_return", "fn main()->u64{#[require_eliminated(computation)]return 2*3+36;}")
write("immutable_fold", "#[require(computation,branch)]fn main()->u64{let base:u64=6;let n:u64=base*7;n}")
write("immutable_shadow", "fn main()->u64{let x:u64=7;#[require(computation)]{let x:u64=8;let y:u64=x*2;y;}#[require(computation)]let n:u64=x*6;return n;}")
write("immutable_branch", "fn main()->u64{let f:bool=true;let g:bool=f&&false;#[require(branch)]if !g{return 42;}else{return 0;}}")
write("invalid_immutable_trap", "fn main()->u64{let x:u64=18446744073709551615;#[require(computation)]return x+1;}")
write("invalid_stmt_computation", "fn main()->u64{let mut x:u64=41;#[require(computation)]let n:u64=x+1;return n;}")
write("invalid_stmt_branch_call", "fn f(x:u64)->u64{x}fn main()->u64{#[require(branch)]let n:u64=f(42);return n;}")
write("invalid_require_branch_dynamic", "#[require(branch)] fn main()->u64{let mut n:u64=1;if n==1{n=42;}else{n=7;}return n;}")
write("invalid_require_computation", "#[require(computation)] fn main()->u64{let mut x:u64=41;return x+1;}")
write("invalid_require_branch_call", "fn helper()->u64{if true{return 42;}else{return 0;}} #[require(branch)] fn main()->u64{helper()}")
write("invalid_pending", "async fn main()->u64{"+"".join(f"let n{i}:u64=await test::pending_once({i});" for i in range(9))+"return n8;}")
write("invalid_pending_sync", "fn main()->u64{return await test::pending_once(42);}")
write("invalid_pending_require", "#[require(no_suspend)] async fn main()->u64{return await test::pending_once(42);}")
write("invalid_implicit", "async fn step()->u64{return 42;}async fn main()->u64{return step();}")
write("invalid_sync_await", "async fn step()->u64{return 42;}fn main()->u64{return await step();}")
write("invalid_require_call", "fn f(x:u64)->u64{x+1}#[require(call)]fn main()->u64{f(41)}")
write("publish", Path("examples/codes/publish-bytes.nk").read_bytes(),
      [("alloc::words", Path("library/alloc/words.nk").read_bytes()),
       ("alloc::publish", Path("library/alloc/publish.nk").read_bytes())])
write("input", "use std::io::input::Input;use std::io::input::Open;use std::io::input::acquire;use std::io::input::length;use std::io::input::byte;use std::io::input::release;fn sum(s:&Input)->u64{let mut i:u64=0;let mut x:u64=0;while i<length(&s){x=x+byte(&s,i);i=i+1;}return x;}fn main()->u64{match acquire(){Open::Ok(s)=>{let x:u64=sum(&s);release(s);return x;},Open::Err(e)=>{return e;},}}",
      [("std::io::input", Path("library/std/io/input.nk").read_bytes())])
(p / "data.bin").write_bytes(bytes([1,2,3,255]))
PY
q="$d/samples"
for n in 1 2 3; do
    for sample in arith nominal borrow publish input ready_async async_input terminal_pending terminal_pending_tail pending_slice pending_overwrite pending_sequence pending_sequence_tail pending_remat pending_remat_sequence pending_slotless pending_slotless_mixed choice_ready choice_pending choice_both named_tail named_tail_import named_single named_multi named_choice_pending named_choice_ready known_choice_pending known_choice_ready known_named_ready known_resumed_ready known_resumed_pending known_resumed_named required_effect_ready required_effect_pending required_effect_resumed expect_warning expect_pending expect_verified expect_function_scope expect_function_modules expect_statement_scope expect_statement_modules expect_statement_verified call_required expect_call_pure expect_call_pending expect_call_ready closed_call_tail closed_call_import closed_call_bool closed_ready_tail closed_ready_import closed_ready_bool composed_sync composed_ready composed_known_if expect_composed_mutable check_folded check_structural expect_check_overflow expect_check_bounds expect_check_statements expect_check_opaque fold_ops fold_scoped fold_if stmt_fold stmt_return immutable_fold immutable_shadow immutable_branch nominal_known_direct nominal_known_alias nominal_known_wrapper; do
        if [[ $sample == expect_* ]]; then
            "$runner" --run-wasm "$d/stage$n.wasm" --input-file "$q/$sample.nkb" \
                --arena-words 131072 --fuel 500000000 --output-file "$q/$sample.stage$n.wasm" \
                2>"$q/$sample.stage$n.warnings"
            if [[ $n != 1 ]]; then cmp "$q/$sample.stage1.warnings" "$q/$sample.stage$n.warnings"; fi
        else
            "$runner" --run-wasm "$d/stage$n.wasm" --input-file "$q/$sample.nkb" \
                --arena-words 131072 --fuel 500000000 --output-file "$q/$sample.stage$n.wasm"
        fi
        wasm-tools validate "$q/$sample.stage$n.wasm"
        if [[ $n != 1 ]]; then cmp "$q/$sample.stage1.wasm" "$q/$sample.stage$n.wasm"; fi
        case "$sample" in
            arith) [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 66 ]] ;;
            nominal) [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]] ;;
            borrow) [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 10 ]] ;;
            input) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm" --input-file "$q/data.bin") == 261 ]] ;;
            ready_async) [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]] ;;
            async_input) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm" --input-file "$q/data.bin") == 5 ]] ;;
            terminal_pending) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 27 ]] ;;
            terminal_pending_tail) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 23 ]] ;;
            pending_slice) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 42 ]] ;;
            pending_overwrite) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 24 ]] ;;
            pending_sequence|pending_sequence_tail) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 42 ]] ;;
            pending_remat|pending_remat_sequence|pending_slotless) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 43 ]] ;;
            choice_ready|choice_pending|choice_both|named_tail|named_tail_import|named_single|named_choice_pending|known_choice_pending|required_effect_pending) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 42 ]] ;;
            pending_slotless_mixed) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 40 ]] ;;
            known_resumed_ready|known_resumed_pending|known_resumed_named|required_effect_resumed) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 43 ]] ;;
            named_multi) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 43 ]] ;;
            named_choice_ready) [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 8 ]] ;;
            expect_warning)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation computation retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 1 ]]
                ;;
            expect_pending)
                [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation allocation unproved at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(grep -c '^warning: optimization expectation async_suspend retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 2 ]]
                ;;
            expect_function_scope)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation computation retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(grep -c '^warning: optimization expectation branch unproved at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 2 ]]
                ;;
            expect_function_modules)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation computation retained at source bytes ' "$q/$sample.stage$n.warnings") == 3 ]]
                [[ $(grep -c '^warning: optimization expectation branch retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 4 ]]
                ;;
            expect_statement_scope)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation computation retained at source bytes ' "$q/$sample.stage$n.warnings") == 2 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 2 ]]
                ;;
            expect_statement_modules)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation computation retained at source bytes ' "$q/$sample.stage$n.warnings") == 5 ]]
                [[ $(grep -c '^warning: optimization expectation branch retained at source bytes ' "$q/$sample.stage$n.warnings") == 2 ]]
                [[ $(grep -c '^warning: optimization expectation branch unproved at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 8 ]]
                ;;
            expect_statement_verified)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ ! -s "$q/$sample.stage$n.warnings" ]]
                ;;
            call_required|closed_call_tail|closed_call_import|closed_call_bool|closed_ready_tail|closed_ready_import|closed_ready_bool|composed_sync|composed_ready|composed_known_if) [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]] ;;
            expect_call_pure)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation call retained at source bytes ' "$q/$sample.stage$n.warnings") == 2 ]]
                [[ $(grep -c '^warning: optimization expectation branch unproved at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 3 ]]
                ;;
            expect_call_pending)
                [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation call retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(grep -c '^warning: optimization expectation allocation unproved at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(grep -c '^warning: optimization expectation async_suspend retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 3 ]]
                ;;
            expect_call_ready)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ ! -s "$q/$sample.stage$n.warnings" ]]
                ;;
            expect_composed_mutable)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation computation retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 1 ]]
                ;;
            check_folded|check_structural) [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]] ;;
            expect_check_overflow)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation overflow_check retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 1 ]]
                ;;
            expect_check_bounds)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation bounds_check retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 1 ]]
                ;;
            expect_check_statements)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation overflow_check retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(grep -c '^warning: optimization expectation bounds_check retained at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 2 ]]
                ;;
            expect_check_opaque)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ $(grep -c '^warning: optimization expectation overflow_check unproved at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(grep -c '^warning: optimization expectation bounds_check unproved at source bytes ' "$q/$sample.stage$n.warnings") == 1 ]]
                [[ $(wc -l < "$q/$sample.stage$n.warnings") == 2 ]]
                ;;
            expect_verified)
                [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]]
                [[ ! -s "$q/$sample.stage$n.warnings" ]]
                ;;
            nominal_known_direct|nominal_known_alias|nominal_known_wrapper|fold_ops|fold_scoped|fold_if|stmt_fold|stmt_return|immutable_fold|immutable_shadow|immutable_branch|known_choice_ready|known_named_ready|required_effect_ready) [[ $(wasmtime run "$q/$sample.stage$n.wasm") == 42 ]] ;;
            publish)
                [[ $("$runner" --run-wasm "$q/$sample.stage$n.wasm" --arena-words 4 --output-file "$q/publish.stage$n.bin") == 0 ]]
                [[ $(wc -c < "$q/publish.stage$n.bin") == 4 ]]
                [[ $(cat "$q/publish.stage$n.bin") == NATK ]]
                ;;
        esac
        echo "stage$n $sample verified"
    done
    for invalid in invalid invalid_pending invalid_pending_sync invalid_pending_require invalid_implicit invalid_sync_await invalid_require_call invalid_require_computation invalid_require_branch_call invalid_require_branch_dynamic invalid_stmt_computation invalid_stmt_branch_call invalid_immutable_trap invalid_choice_dead_arm invalid_resumed_choice_dead_arm invalid_effect_save invalid_effect_alloc invalid_effect_dynamic_branch invalid_expect_hard invalid_expect_function_hard invalid_expect_function_effect invalid_expect_statement_nested invalid_expect_statement_hard invalid_expect_statement_effect invalid_require_call_pending invalid_require_call_statement invalid_closed_call_trap invalid_closed_call_callee invalid_closed_ready_trap invalid_closed_ready_callee invalid_composed_trap invalid_composed_dead invalid_check_overflow invalid_check_bounds invalid_check_finite invalid_nominal_dynamic invalid_nominal_dead_type; do
        if "$runner" --run-wasm "$d/stage$n.wasm" --input-file "$q/$invalid.nkb" \
                --arena-words 131072 --fuel 500000000 --output-file "$q/$invalid.stage$n.wasm"; then
            echo "$invalid source unexpectedly succeeded" >&2
            exit 1
        fi
        [[ ! -e "$q/$invalid.stage$n.wasm" ]]
        echo "stage$n rejected $invalid source without publishing"
    done
done
