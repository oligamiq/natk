#!/bin/sh
# Verify the 2027-01-01 tutorial additions with the installed released CLI.
set -eu
if [ "$#" -ne 1 ]; then
    echo "Usage: $0 NATK_CLI" >&2; exit 2
fi
cli=$(command -v "$1")
cli=$(realpath "$cli")
cd "$(dirname "$0")/../.."
tmp=$(mktemp -d "${TMPDIR:-/tmp}/natk-book-current.XXXXXX")
printf 'Evidence: %s\n' "$tmp"
passed=0
pass() { passed=$((passed+1)); printf 'PASS %s\n' "$1"; }
value() {
    name=$1; expect=$2; shift 2
    "$cli" run "$@" >"$tmp/$name.out" 2>"$tmp/$name.err"
    printf '%s\n' "$expect" >"$tmp/$name.expected"
    cmp "$tmp/$name.expected" "$tmp/$name.out"
    pass "$name"
}
reject() {
    name=$1; pattern=$2; shift 2
    if "$cli" "$@" >"$tmp/$name.out" 2>"$tmp/$name.err"; then
        echo "Unexpected success: $name" >&2; exit 1
    fi
    grep -F "$pattern" "$tmp/$name.err" >/dev/null
    pass "$name"
}
# Shared allowlist for exact complete source blocks in the browser book.
while IFS="$(printf '\t')" read -r name expect source module module_source; do
    case "$name" in \#*|'') continue ;; esac
    # The CLI already registers core::result; the browser needs its source.
    if [ -n "$module" ] && [ "$module" != core::result ]; then
        value "$name" "$expect" "$source" --module "$module" "$module_source"
    else
        value "$name" "$expect" "$source"
    fi
done < book/examples/runnable.tsv
for variant in result-explicit result-error; do
    sed 's/double(false)/double(true)/' "book/examples/$variant.nk" >"$tmp/$variant-success.nk"
    value "$variant-success" 20 "$tmp/$variant-success.nk"
done
sed 's/let mut count: u64/let mut count/' book/examples/variables.nk >"$tmp/inferred.nk"
value inferred 8 "$tmp/inferred.nk"
"$cli" expand examples/codes/ownership.nk --stage lowered >"$tmp/lowered.out"
for token in 'loan_mut counter' 'loan_shared counter' 'restore_owner counter'; do
    grep -F "$token" "$tmp/lowered.out" >/dev/null
done
pass borrow_lowered
for form in elided named aggregate compound; do
    reject "region-$form" 'region signature source checked; public representation and owner provenance are not established' check "book/examples/region-$form.nk"
    reject "region-$form-build" 'public representation and owner provenance are not established' build "book/examples/region-$form.nk" -o "$tmp/region-$form.wasm"
    test ! -e "$tmp/region-$form.wasm"
done
reject region-ambiguous 'ambiguous output region' check book/examples/region-ambiguous.nk
# Swapping only the declared output regions must be rejected, not gated as valid.
sed "s/-> (Option<Node @ id<'x>>, Node @ id<'y>)/-> (Option<Node @ id<'y>>, Node @ id<'x>)/" book/examples/region-compound.nk >"$tmp/region-compound-swapped.nk"
reject region-compound-swapped 'return region relation' check "$tmp/region-compound-swapped.nk"
reject region-existential 'existential result owner construction or packing not established' check book/examples/region-existential.nk
reject region-existential-build 'existential result owner construction or packing not established' build book/examples/region-existential.nk -o "$tmp/region-existential.wasm"
test ! -e "$tmp/region-existential.wasm"
sed "s/new_arena() -> exists<'r>/new_arena<'r>() ->/" book/examples/region-existential.nk >"$tmp/region-return-only.nk"
reject region-return-only 'return-only region' check "$tmp/region-return-only.nk"
sed "s/new_arena() ->/new_arena(x: Arena<'r>) ->/" book/examples/region-existential.nk >"$tmp/region-existential-input.nk"
reject region-existential-input 'undeclared explicit region binder' check "$tmp/region-existential-input.nk"
reject region-owner-witness 'region signature source checked; public representation and owner provenance are not established' check book/examples/region-owner-witness.nk
reject region-owner-witness-build 'public representation and owner provenance are not established' build book/examples/region-owner-witness.nk -o "$tmp/region-owner-witness.wasm"
test ! -e "$tmp/region-owner-witness.wasm"
sed 's/raw: open(budget)/raw: 0/' book/examples/region-owner-witness.nk >"$tmp/region-owner-witness-missing.nk"
reject region-owner-witness-missing 'existential result owner construction or packing not established' check "$tmp/region-owner-witness-missing.nk"
reject region-owner-repack 'region signature source checked; public representation and owner provenance are not established' check book/examples/region-owner-repack.nk
reject region-owner-repack-build 'public representation and owner provenance are not established' build book/examples/region-owner-repack.nk -o "$tmp/region-owner-repack.wasm"
test ! -e "$tmp/region-owner-repack.wasm"
sed 's/return moved;/return arena;/' book/examples/region-owner-repack.nk >"$tmp/region-owner-repack-moved.nk"
reject region-owner-repack-moved 'existential result owner construction or packing not established' check "$tmp/region-owner-repack-moved.nk"
reject region-owner-disposition 'region signature source checked; public representation and owner provenance are not established' check book/examples/region-owner-disposition.nk
reject region-owner-disposition-build 'public representation and owner provenance are not established' build book/examples/region-owner-disposition.nk -o "$tmp/region-owner-disposition.wasm"
test ! -e "$tmp/region-owner-disposition.wasm"
reject region-owner-discard 'ordinary existential owner disposition not established' check book/examples/region-owner-discard.nk
reject region-owner-discard-build 'ordinary existential owner disposition not established' build book/examples/region-owner-discard.nk -o "$tmp/region-owner-discard.wasm"
test ! -e "$tmp/region-owner-discard.wasm"
reject region-owner-transfer 'region signature source checked; public representation and owner provenance are not established' check book/examples/region-owner-transfer.nk
reject region-owner-transfer-build 'public representation and owner provenance are not established' build book/examples/region-owner-transfer.nk -o "$tmp/region-owner-transfer.wasm"
test ! -e "$tmp/region-owner-transfer.wasm"
reject region-owner-transfer-moved 'ordinary existential owner disposition not established' check book/examples/region-owner-transfer-moved.nk
reject region-owner-transfer-moved-build 'ordinary existential owner disposition not established' build book/examples/region-owner-transfer-moved.nk -o "$tmp/region-owner-transfer-moved.wasm"
test ! -e "$tmp/region-owner-transfer-moved.wasm"
reject region-owner-dispose 'region signature source checked; public representation and owner provenance are not established' check book/examples/region-owner-dispose.nk
reject region-owner-dispose-build 'public representation and owner provenance are not established' build book/examples/region-owner-dispose.nk -o "$tmp/region-owner-dispose.wasm"
test ! -e "$tmp/region-owner-dispose.wasm"
reject region-owner-dispose-moved 'ordinary existential owner disposition not established' check book/examples/region-owner-dispose-moved.nk
reject region-owner-dispose-moved-build 'ordinary existential owner disposition not established' build book/examples/region-owner-dispose-moved.nk -o "$tmp/region-owner-dispose-moved.wasm"
test ! -e "$tmp/region-owner-dispose-moved.wasm"
reject trait-missing 'missing trait method' check book/examples/trait-missing.nk
reject trait-ambiguous 'ambiguous associated member' check book/examples/trait-ambiguous.nk
reject trait-bound-missing 'concrete type does not implement required trait' check book/examples/trait-bound-missing.nk
printf 'Current tutorial verification: %s cases passed; 0 failed\n' "$passed"
