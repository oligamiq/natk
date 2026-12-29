#!/bin/sh
# Create an isolated, disposable teaching snapshot. No source checkout edits.
set -eu
baseline=10caf9b8e696acbdbd987cbdd03da8334e86e01b
usage() {
  printf 'Usage: %s [--compiler-ref COMMIT_OR_REF] NEW_DIRECTORY\n' "$0" >&2
  exit 2
}
ref=$baseline
if [ "${1:-}" = --compiler-ref ]; then
  [ "$#" -eq 3 ] || usage
  ref=$2
  shift 2
fi
[ "$#" -eq 1 ] || usage
case "$1" in -*) usage;; esac
root=$(git -C "$(dirname -- "$0")/../.." rev-parse --show-toplevel)
# Resolve before making a directory: both inputs must be committed objects.
compiler=$(git -C "$root" rev-parse --verify --end-of-options "$ref^{commit}")
book=$(git -C "$root" rev-parse --verify HEAD^{commit})
git -C "$root" cat-file -e "$book:book/book.toml"
mkdir -m 700 -- "$1"
dest=$(cd -- "$1" && pwd -P)
mkdir -- "$dest/source"
# Independently archive the selected compiler and this committed book. Exclude
# any book in the compiler tree so deleted/renamed chapters cannot leak in.
# Never read or copy the user's untracked natk/ member.
git -C "$root" archive --format=tar "$compiler" -- . ':!book' > "$dest/compiler.tar"
tar -xf "$dest/compiler.tar" -C "$dest/source"
git -C "$root" archive --format=tar "$book" -- book > "$dest/book.tar"
tar -xf "$dest/book.tar" -C "$dest/source"
rm -- "$dest/compiler.tar" "$dest/book.tar"
cd "$dest/source"
if [ ! -f natk/Cargo.toml ]; then
  # The tracked workspace references natk/ but this member may be absent.
  # This manifest only makes the existing locked example crate buildable.
  # It implements no Natk language functionality and is not installed.
  if [ -e natk ]; then
    printf 'Incomplete natk member already exists; stopping.\n' >&2
    exit 1
  fi
  mkdir -p natk/src
  cat > natk/Cargo.toml <<'MANIFEST'
[package]
name = "natk"
version = "0.1.0"
edition = "2024"

[dependencies]
natk-core = { path = "../natk-core" }
MANIFEST
  printf '%s\n' '// Teaching workspace placeholder, not the Natk CLI.' 'fn main() {}' > natk/src/main.rs
  printf 'Generated a teaching-only workspace member in the copy.\n'
fi
if [ "$compiler" = "$baseline" ]; then
  mode=edition-baseline
else
  mode=explicit-override
  printf 'Independent compiler override; rerun checks before attributing edition results to it.\n'
fi
printf 'Compiler: %s\nBook: %s\nMode: %s\n' "$compiler" "$book" "$mode" > "$dest/SNAPSHOT.txt"
cat "$dest/SNAPSHOT.txt"
printf 'Source directory: %s/source\n' "$dest"
printf 'Set CARGO_TARGET_DIR=%s/target before building.\n' "$dest"
