#!/usr/bin/env bash
# Pinned Linux CI tool archives. Extract into the ephemeral runner, not source.
set -euo pipefail
: "${RUNNER_TEMP:?}" "${GITHUB_PATH:?}" "${GITHUB_ENV:?}"
root="$RUNNER_TEMP/natk-tools"
mkdir -p "$root"
download() {
  local url=$1 sha=$2 file=$3
  curl --fail --location --retry 3 "$url" --output "$file"
  printf '%s  %s\n' "$sha" "$file" | sha256sum -c -
}
for tool in "$@"; do
  case "$tool" in
    wasm-tools)
      p="$root/wasm-tools"
      mkdir "$p"
      download https://github.com/bytecodealliance/wasm-tools/releases/download/v1.252.0/wasm-tools-1.252.0-x86_64-linux.tar.gz \
        097b1181d5b2bc3f2ebc44b4e72edf18308902023f1f1483a1a7dc1268ea988d "$p/archive.tar.gz"
      tar -xzf "$p/archive.tar.gz" --strip-components=1 -C "$p"
      echo "$p" >> "$GITHUB_PATH"
      "$p/wasm-tools" --version
      ;;
    wasmtime)
      p="$root/wasmtime"
      mkdir "$p"
      download https://github.com/bytecodealliance/wasmtime/releases/download/v49.0.0/wasmtime-v49.0.0-x86_64-linux.tar.xz \
        a956c279ac6e80109369a285db30fc46f68239fa1bbeb03ccfa8e913bbca85fc "$p/archive.tar.xz"
      tar -xJf "$p/archive.tar.xz" --strip-components=1 -C "$p"
      echo "$p" >> "$GITHUB_PATH"
      "$p/wasmtime" --version
      ;;
    mdbook)
      p="$root/mdbook"
      mkdir "$p"
      download https://github.com/rust-lang/mdBook/releases/download/v0.5.3/mdbook-v0.5.3-x86_64-unknown-linux-gnu.tar.gz \
        e2fd508a4fac06cbaa9f88b97d27bdc3b55a08946304ca845879fe26a3699e11 "$p/archive.tar.gz"
      tar -xzf "$p/archive.tar.gz" -C "$p"
      echo "$p" >> "$GITHUB_PATH"
      "$p/mdbook" --version
      ;;
    wasi-sdk)
      p="$root/wasi-sdk"
      mkdir "$p"
      download https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-33/wasi-sdk-33.0-x86_64-linux.tar.gz \
        0ba8b5bfaeb2adf3f29bab5841d76cf5318ab8e1642ea195f88baba1abd47bce "$p/archive.tar.gz"
      tar -xzf "$p/archive.tar.gz" --strip-components=1 -C "$p"
      echo "WASI_SDK_PATH=$p" >> "$GITHUB_ENV"
      "$p/bin/clang" --version
      ;;
    wabt)
      p="$root/wabt"
      mkdir "$p"
      # The distribution package pins the browser JS and notices. Extract
      # these data files only; its system executable may require newer libc.
      download 'https://archive.ubuntu.com/ubuntu/pool/universe/w/wabt/wabt_1.0.36+dfsg+~cs1.0.36-2ubuntu1_amd64.deb' \
        febaa4935e2982d83b21c75938773f226fa8bf22145f6a3bee25da9e98b0273b "$p/wabt.deb"
      dpkg-deb -x "$p/wabt.deb" "$p/ubuntu"
      echo "WABT_JS=$p/ubuntu/usr/lib/x86_64-linux-gnu/nodejs/wabt/index.js" >> "$GITHUB_ENV"
      echo "WABT_COPYRIGHT=$p/ubuntu/usr/share/doc/wabt/copyright" >> "$GITHUB_ENV"
      echo "WABT_LICENSE=/usr/share/common-licenses/Apache-2.0" >> "$GITHUB_ENV"
      # Independent native wasm2wat oracle from the same upstream version,
      # built upstream for Ubuntu 20.04 and compatible with our CI host.
      download https://github.com/WebAssembly/wabt/releases/download/1.0.36/wabt-1.0.36-ubuntu-20.04.tar.gz \
        4aa0929db06c2376cc76f6d9e920dbde2ea6f1fd55bbaed6cd65167e9e39ecd3 "$p/archive.tar.gz"
      mkdir "$p/native"
      tar -xzf "$p/archive.tar.gz" --strip-components=1 -C "$p/native"
      echo "$p/native/bin" >> "$GITHUB_PATH"
      "$p/native/bin/wasm2wat" --version
      ;;
    *) echo "Unknown CI tool $tool" >&2; exit 2 ;;
  esac
done
