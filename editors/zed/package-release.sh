#!/usr/bin/env bash
# Build a precompiled Zed extension from the tracked checkout; never publish.
set -euo pipefail
umask 022
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
rev=$(git -C "$repo" rev-parse --verify HEAD)
[[ $# -le 2 ]] || { echo "Usage: $0 [new-output-directory] [zed-vVERSION]" >&2; exit 2; }
version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' "$here/extension.toml.in")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid extension version" >&2; exit 1; }
cargo_version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' "$here/Cargo.toml")
[[ "$cargo_version" == "$version" ]] || { echo "Cargo and extension manifest versions differ" >&2; exit 1; }
tag="${2:-zed-v$version}"
[[ "$tag" == "zed-v$version" ]] || { echo "Tag must be zed-v$version (got $tag)" >&2; exit 1; }
out="${1:-$repo/target/zed-release-$version}"
[[ ! -e "$out" && ! -L "$out" ]] || { echo "Output exists: $out" >&2; exit 1; }
# Reject a manifest claiming a Git SHA while actually building modified or
# untracked sources. Packaging scripts/docs may be changed independently.
sources=(editors/zed/Cargo.toml editors/zed/Cargo.lock editors/zed/extension.toml.in
         editors/zed/src editors/zed/grammar editors/zed/languages)
git -C "$repo" diff --quiet HEAD -- "${sources[@]}" || { echo "Release sources differ from HEAD" >&2; exit 1; }
[[ -z "$(git -C "$repo" ls-files --others --exclude-standard -- "${sources[@]}")" ]] ||
  { echo "Release sources contain untracked files" >&2; exit 1; }

sdk="${WASI_SDK_PATH:-/opt/wasi-sdk}"
[[ -x "$sdk/bin/clang" ]] || { echo "Set WASI_SDK_PATH to a WASI SDK containing bin/clang" >&2; exit 1; }
for tool in cargo wasm-tools zip unzip sha256sum; do command -v "$tool" >/dev/null; done
build_dir="${CARGO_TARGET_DIR:-$repo/target/zed-release-cargo}"
mkdir -p "$build_dir"
build_dir=$(cd -- "$build_dir" && pwd)
mkdir -p -- "$(dirname -- "$out")"
tmp=$(mktemp -d "$(dirname -- "$out")/.zed-release.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
ext="$tmp/natk"
mkdir -p "$ext/grammars" "$ext/languages/natk"
# Zed's GrammarManifestEntry.path allows a grammar in a subdirectory. Pin
# the actual repository revision, not the developer's absolute checkout.
sed -e 's|@GRAMMAR_REPOSITORY@|https://github.com/oligamiq/natk|' \
    -e "s|@GRAMMAR_REV@|$rev|" \
    -e '/^rev = /a path = "editors/zed/grammar"' \
    "$here/extension.toml.in" > "$ext/extension.toml"
for query in config.toml brackets.scm highlights.scm; do
  cp -- "$here/languages/natk/$query" "$ext/languages/natk/$query"
done

# Keep the mandatory zed:api-version section; do not use wasm-tools strip
# with its default "all custom except standard" policy.
RUSTC_WRAPPER="" CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$repo=natk"$'\x1f'"--remap-path-prefix=$HOME/.cargo=cargo" \
  cargo build --locked --manifest-path "$here/Cargo.toml" --target wasm32-wasip2 --release --target-dir "$build_dir"
wasm-tools strip --delete '^(\.debug_|\.zdebug_)' \
  "$build_dir/wasm32-wasip2/release/natk_zed.wasm" -o "$ext/extension.wasm"
# Build a freestanding Tree-sitter side module. WASI SDK 33 otherwise
# links libc initialization (__wasi_init_tp), which Zed's WasmStore rejects.
# The generated Natk parser uses no C runtime or external scanner.
grammar="$here/grammar/src"
"$sdk/bin/clang" -fPIC -shared -nostdlib -Os -Wl,--no-entry -Wl,--export=tree_sitter_natk \
  -Wl,--max-memory=4294967296 -o "$ext/grammars/natk.wasm" -I "$grammar" "$grammar/parser.c"
wasm-tools validate "$ext/extension.wasm"
wasm-tools validate "$ext/grammars/natk.wasm"
wasm-tools objdump "$ext/extension.wasm" > "$tmp/component.dump"
grep -Fq '"zed:api-version"' "$tmp/component.dump" || { echo "Missing Zed extension ABI version" >&2; exit 1; }
wasm-tools print "$ext/grammars/natk.wasm" > "$tmp/grammar.wat"
grep -Fq '(export "tree_sitter_natk"' "$tmp/grammar.wat" || { echo "Missing Tree-sitter export" >&2; exit 1; }

# Six explicit files only; normalize ZIP timestamps and modes. No sources,
# local paths, credentials, target directory or toolchain binaries are shipped.
files=(natk/extension.toml natk/extension.wasm natk/grammars/natk.wasm
       natk/languages/natk/brackets.scm natk/languages/natk/config.toml
       natk/languages/natk/highlights.scm)
archive="natk-zed-extension-$version.zip"
(
  cd -- "$tmp"
  chmod 644 -- "${files[@]}"
  TZ=UTC touch -t 200001010000 -- "${files[@]}"
  TZ=UTC zip -q -X -9 "$archive" "${files[@]}"
  unzip -tq "$archive"
  sha256sum "$archive" > "$archive.sha256"
)
# Claim the named output only once the built package has passed validation.
mkdir -- "$out"
mv -- "$tmp/$archive" "$tmp/$archive.sha256" "$out/"
printf '%s\n' "Built from $rev: $out/$archive"
