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
  natk/extension.toml \
  natk/extension.wasm \
  natk/grammars/natk.wasm \
  natk/languages/natk/brackets.scm \
  natk/languages/natk/config.toml \
  natk/languages/natk/highlights.scm)
[[ "$actual" == "$expected" ]]
unzip -q "$archive" -d "$tmp/install"
ext="$tmp/install/natk"
grep -Fx 'repository = "https://github.com/oligamiq/natk"' "$ext/extension.toml"
grep -Fx "rev = \"$rev\"" "$ext/extension.toml"
grep -Fx 'path = "editors/zed/grammar"' "$ext/extension.toml"
if grep -Eq '@GRAMMAR_|file://|/home/' "$ext/extension.toml"; then
  echo "Manifest contains a local path or placeholder" >&2; exit 1
fi
# Headless Zed's prepare_extension reads the actual manifest paths on SSH,
# not the local extension index. A discovered config alone is insufficient.
python3 - "$ext" <<'PYTEST'
from pathlib import Path
import sys, tomllib
root = Path(sys.argv[1])
manifest = tomllib.loads((root / "extension.toml").read_text())
assert manifest["id"] == "natk" == root.name, "extension ID must match natk archive root"
languages = [tomllib.loads((root / path / "config.toml").read_text())
             for path in manifest.get("languages", [])]
assert [c["name"] for c in languages] == ["Natk"], "remote language registration missing Natk"
assert languages[0]["path_suffixes"] == ["nk"]
assert languages[0]["grammar"] in manifest["grammars"]
assert manifest["language_servers"]["natk-lsp"]["languages"] == ["Natk"]
print("PASS: remote manifest language path resolves Natk, .nk, grammar and LSP")
PYTEST
for query in config.toml brackets.scm highlights.scm; do
  cmp "$here/languages/natk/$query" "$ext/languages/natk/$query"
done
wasm-tools validate "$ext/extension.wasm"
wasm-tools validate "$ext/grammars/natk.wasm"
wasm-tools objdump "$ext/extension.wasm" > "$tmp/component.dump"
grep -F '"zed:api-version"' "$tmp/component.dump"
wasm-tools print "$ext/grammars/natk.wasm" > "$tmp/grammar.wat"
grep -F '(export "tree_sitter_natk"' "$tmp/grammar.wat"
# The actual Zed 1.33.0 Tree-sitter runtime rejects WASI init imports
# even when the module validates. This parser is freestanding: allow only
# the standard relocatable Tree-sitter memory/table/globals.
actual_imports=$(sed -n 's/^[[:space:]]*(import "env" "\([^"]*\)".*/\1/p' "$tmp/grammar.wat" | LC_ALL=C sort)
expected_imports=$(printf '%s\n' __indirect_function_table __memory_base __table_base memory | LC_ALL=C sort)
[[ "$actual_imports" == "$expected_imports" ]] || { printf 'Invalid Tree-sitter grammar imports:\n%s\n' "$actual_imports" >&2; exit 1; }
[[ $(grep -c '^[[:space:]]*(import ' "$tmp/grammar.wat") == 4 ]]
echo "PASS: freestanding Tree-sitter import ABI"
bash "$here/package-release.sh" "$tmp/repeat" "zed-v$version"
cmp "$archive" "$tmp/repeat/$(basename "$archive")"
if bash "$here/package-release.sh" "$tmp/out" "zed-v$version"; then
  echo "unexpected overwrite of previous package" >&2; exit 1
fi
echo "PASS: reproducible prebuilt release ZIP, checksum, manifest, ABI and non-overwrite"
