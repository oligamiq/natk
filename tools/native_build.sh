#!/usr/bin/env bash
# Build with an already prepared native P2 source framer and compiler.
set -euo pipefail
usage() {
    cat <<'HELP'
Usage: native_build.sh --framer FRAMER.wasm --compiler COMPILER.wasm
                       --output NEW.wasm --dir HOST::MOUNT [--dir ...]
All source grants and both trusted components are explicit. The framer's
selected manifest must already exist. Output must not already exist.
HELP
}
fail() { echo "native_build: $*" >&2; exit 2; }
framer= compiler= output=
grants=()
while (( $# )); do
    case "$1" in
        -h|--help) usage; exit 0 ;;
        --framer|--compiler|--output|--dir)
            (( $# >= 2 )) && [[ -n $2 ]] || fail "$1 requires a value"
            case "$1" in
                --framer) [[ -z $framer ]] || fail "duplicate --framer"; framer=$2 ;;
                --compiler) [[ -z $compiler ]] || fail "duplicate --compiler"; compiler=$2 ;;
                --output) [[ -z $output ]] || fail "duplicate --output"; output=$2 ;;
                --dir) grants+=(--dir "$2") ;;
            esac
            shift 2 ;;
        *) fail "unknown option: $1" ;;
    esac
done
[[ -n $framer && -n $compiler && -n $output && ${#grants[@]} -gt 0 ]] || { usage >&2; exit 2; }
[[ -f $framer && -f $compiler ]] || fail "both trusted component files must exist"
# Make positional Wasm paths absolute, including caller paths starting with '-'.
[[ $framer = /* ]] || framer="$PWD/$framer"
[[ $compiler = /* ]] || compiler="$PWD/$compiler"
[[ $output = /* ]] || output="$PWD/$output"
[[ $output != */ ]] || fail "output must name a file"
[[ ! -e $output && ! -L $output ]] || fail "output already exists: $output"
parent=${output%/*}
[[ -n $parent ]] || parent=/
[[ -d $parent ]] || fail "output parent must exist"
# Same-directory temporary files; GNU ln -T publishes a new hardlink
# atomically, never follows an existing target directory, and never overwrites.
work=$(mktemp -d -- "$parent/.natk-native-build.XXXXXXXX")
cleanup() { rm -f -- "$work/request.nkb" "$work/artifact.wasm"; rmdir -- "$work"; }
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP
# Only the framer gets the explicit caller-approved directory grants.
wasmtime run "${grants[@]}" "$framer" > "$work/request.nkb"
[[ -s $work/request.nkb ]] || fail "framer produced no request"
wasmtime run "$compiler" < "$work/request.nkb" > "$work/artifact.wasm"
[[ -s $work/artifact.wasm ]] || fail "compiler produced no artifact"
ln -T -- "$work/artifact.wasm" "$output"
printf '%s\n' "$output"
