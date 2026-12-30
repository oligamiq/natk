#!/usr/bin/env bash
# Validate one coherent immutable asset set before publication. No stable
# release/tag is modified; a rerun either verifies the same existing release
# or fails closed. --verify-only is a local, non-publishing acceptance check.
set -euo pipefail
[[ $# == 1 || ( $# == 2 && $2 == --verify-only ) ]] ||
  { echo "Usage: $0 ASSET_DIRECTORY [--verify-only]" >&2; exit 2; }
: "${GITHUB_SHA:?source commit}"
[[ "$GITHUB_SHA" =~ ^[0-9a-f]{40}$ ]]
root=$(git rev-parse --show-toplevel)
[[ $(git -C "$root" rev-parse HEAD) == "$GITHUB_SHA" ]]
version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' "$root/editors/zed/extension.toml.in")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
cd "$1"
names=(
  "natk-tools-x86_64-unknown-linux-gnu-$GITHUB_SHA.zip"
  "natk-tools-x86_64-pc-windows-msvc-$GITHUB_SHA.zip"
  "natk-zed-extension-$version-$GITHUB_SHA.zip"
  "natk-playground-$GITHUB_SHA.zip"
  "natk-tutorial-$GITHUB_SHA.zip"
)
files=()
for name in "${names[@]}"; do
  [[ -f "$name" && ! -L "$name" && -f "$name.sha256" && ! -L "$name.sha256" ]]
  [[ $(sha256sum "$name") == "$(cat "$name.sha256")" ]] ||
    { echo "Checksum mismatch for $name" >&2; exit 1; }
  unzip -tq "$name"
  files+=("$name" "$name.sha256")
done
expected=$(printf '%s\n' "${files[@]}" | LC_ALL=C sort)
actual=$(find . -mindepth 1 -maxdepth 1 -printf '%f\n' | LC_ALL=C sort)
[[ "$expected" == "$actual" ]] || { echo "Unexpected/incomplete release asset set" >&2; exit 1; }

python3 "$root/ci/verify-assets.py" "$GITHUB_SHA" "$version"
echo "Verified all five peripheral archives for $GITHUB_SHA"
[[ ${2:-} == --verify-only ]] && exit 0
: "${GITHUB_REPOSITORY:?repository}" "${GH_TOKEN:?GitHub action token}"
tag="tooling-$GITHUB_SHA"
verify_tag() {
  [[ $(gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$tag" --jq '.object.type+":"+.object.sha') == "commit:$GITHUB_SHA" ]]
}
verify_remote() {
  verify_tag
  # Check every remote asset digest, including both archive and checksum, not
  # merely the existence of a prerelease with our chosen name.
  gh api "repos/$GITHUB_REPOSITORY/releases/tags/$tag" > "$RUNNER_TEMP/peripheral-release.json"
  python3 - "$RUNNER_TEMP/peripheral-release.json" "${files[@]}" <<'PY'
import hashlib,json,sys
from pathlib import Path
release=json.loads(Path(sys.argv[1]).read_text())
assert release["prerelease"] and not release["draft"], "not published prerelease"
expected={p:"sha256:"+hashlib.sha256(Path(p).read_bytes()).hexdigest() for p in sys.argv[2:]}
actual={a["name"]:a["digest"] for a in release["assets"]}
assert actual==expected, "remote release does not exactly match checked assets; never overwrite"
print(release["html_url"])
PY
}
if gh release view "$tag" --repo "$GITHUB_REPOSITORY" >/dev/null 2>&1; then
  verify_remote
  echo "Identical per-commit prerelease already exists; no overwrite"
  exit 0
fi
# If a tag exists from a previous interrupted run, require the exact commit.
if gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$tag" >/dev/null 2>&1; then verify_tag; fi
gh release create "$tag" "${files[@]}" --repo "$GITHUB_REPOSITORY" \
  --target "$GITHUB_SHA" --prerelease --latest=false \
  --title "Natk peripheral tools ${GITHUB_SHA:0:12}" \
  --notes "Automatically verified artifacts for source $GITHUB_SHA. CLI and LSP native binaries (Linux and Windows), precompiled Zed extension, browser Playground with freshly verified native compiler fixed point, and tutorial HTML. Each ZIP has a SHA-256 sidecar. This prerelease does not replace the stable Zed Releases. Playground ZIP publication alone does not deploy Cloudflare Pages."
verify_remote
