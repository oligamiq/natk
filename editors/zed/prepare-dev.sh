#!/usr/bin/env bash
# Prepare an independent, locally installable Zed dev extension.
# No global settings, package installation, network or remote publication.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
out="${1:-"$here/../../target/zed-dev"}"
mkdir -p -- "$(dirname -- "$out")"
if [[ -e "$out" ]]; then
  printf 'Output already exists; choose a new directory: %s\n' "$out" >&2
  exit 1
fi
mkdir -- "$out"
out=$(cd -- "$out" && pwd)
mkdir "$out/grammar" "$out/extension"
cp -R "$here/grammar/." "$out/grammar/"
git -C "$out/grammar" init -q
git -C "$out/grammar" add -- grammar.js tree-sitter.json LICENSE.tree-sitter src
git -C "$out/grammar" -c user.name='Natk local grammar' -c user.email='natk-local@invalid' -c commit.gpgsign=false commit -qm 'Local editor grammar snapshot'
rev=$(git -C "$out/grammar" rev-parse HEAD)
grammar_path="$out/grammar"
if command -v cygpath >/dev/null 2>&1; then
  grammar_path="/$(cygpath -m "$grammar_path")"
fi
# Git's file:// transport accepts normal absolute paths, including spaces.
url="file://$grammar_path"
cp "$here/Cargo.toml" "$here/Cargo.lock" "$out/extension/"
cp -R "$here/src" "$here/languages" "$out/extension/"
# Escape sed's replacement metacharacters without involving a shell expansion.
url=$(printf '%s' "$url" | sed 's/[&|\\]/\\&/g')
sed -e "s|@GRAMMAR_REPOSITORY@|$url|" -e "s|@GRAMMAR_REV@|$rev|" "$here/extension.toml.in" > "$out/extension/extension.toml"
printf 'Zed: Install Dev Extension → %s\n' "$out/extension"
