#!/usr/bin/env bash
# End-to-end package acceptance test, no publishing.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
rev=$(git -C "$repo" rev-parse HEAD)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' "$here/extension.toml.in")
[[ -n "$version" ]]
if bash "$here/package-release.sh" "$tmp/bad-tag" "zed-v0.0.0"; then
  echo "unexpected acceptance of mismatched tag" >&2; exit 1
fi
[[ ! -e "$tmp/bad-tag" ]]
bash "$here/package-release.sh" "$tmp/out" "zed-v$version"
archive="$tmp/out/natk-zed-extension-$version.zip"
(cd "$tmp/out" && sha256sum -c "$(basename "$archive").sha256")
unzip -tq "$archive"
actual=$(unzip -Z1 "$archive" | LC_ALL=C sort)
expected=$(printf '%s\n' \
  natk-local/extension.toml \
  natk-local/extension.wasm \
  natk-local/grammars/natk.wasm \
  natk-local/languages/natk/brackets.scm \
  natk-local/languages/natk/config.toml \
  natk-local/languages/natk/highlights.scm)
[[ "$actual" == "$expected" ]]
unzip -q "$archive" -d "$tmp/install"
ext="$tmp/install/natk-local"
grep -Fx 'repository = "https://github.com/oligamiq/natk"' "$ext/extension.toml"
grep -Fx "rev = \"$rev\"" "$ext/extension.toml"
grep -Fx 'path = "editors/zed/grammar"' "$ext/extension.toml"
if grep -Eq '@GRAMMAR_|file://|/home/' "$ext/extension.toml"; then
  echo "Manifest contains a local path or placeholder" >&2; exit 1
fi
for query in config.toml brackets.scm highlights.scm; do
  cmp "$here/languages/natk/$query" "$ext/languages/natk/$query"
done
wasm-tools validate "$ext/extension.wasm"
wasm-tools validate "$ext/grammars/natk.wasm"
wasm-tools objdump "$ext/extension.wasm" > "$tmp/component.dump"
grep -F '"zed:api-version"' "$tmp/component.dump"
wasm-tools print "$ext/grammars/natk.wasm" > "$tmp/grammar.wat"
grep -F '(export "tree_sitter_natk"' "$tmp/grammar.wat"
bash "$here/package-release.sh" "$tmp/repeat" "zed-v$version"
cmp "$archive" "$tmp/repeat/$(basename "$archive")"
if bash "$here/package-release.sh" "$tmp/out" "zed-v$version"; then
  echo "unexpected overwrite of previous package" >&2; exit 1
fi
echo "PASS: reproducible prebuilt release ZIP, checksum, manifest, ABI and non-overwrite"
