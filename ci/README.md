# Peripheral tool CI and releases

The [Natk peripheral tools workflow](https://github.com/oligamiq/natk/actions/workflows/peripheral-tools.yml)
runs on main changes affecting the compiler, tooling, standard library,
examples, Zed, Playground, or tutorial, and by manual dispatch. Changes outside
these paths do not trigger it. A new main push supersedes an older in-progress
run. All outputs in a published set refer to the same full Git commit.

| Artifact | Verification |
| --- | --- |
| Linux x86-64 and Windows x86-64 CLI + LSP ZIP | Native Rust release build and real CLI/stdio LSP tests; Linux full suites, Windows selected runtime/formatter/protocol suites |
| Precompiled Zed ZIP | Existing Zed package and freestanding Tree-sitter ABI/reproducibility checks |
| Playground static ZIP | Actual Stage0 builds native compiler; three identical native compiler generations; validated Wasm, native sample output, packaged browser SHA pins, Node + real Chrome integration |
| Tutorial HTML ZIP | Current book and compiler snapshot; full executable example suite, then mdBook build |

Each archive has a SHA-256 sidecar. The native and book archives also carry
`BUILD.json` with the exact commit and file digests. The Zed manifest pins its
grammar commit; the Playground has `compiler-proof.json` and a per-file manifest.
Release assets use full source SHA in the filenames.

Successful main runs publish an immutable prerelease tagged
`tooling-<full-commit-sha>`. The [stable Zed release workflow](../.github/workflows/zed-release.yml)
and existing `zed-v*` tags are unchanged; the prerelease never becomes GitHub's
"Latest" stable release. Download the desired commit's archive from
[Releases](https://github.com/oligamiq/natk/releases), or use the artifacts in a
specific Actions run. A failed job does not publish a partial set. A rerun does
not overwrite a previous release; if that commit already exists, its exact
remote asset digests must match. Use a full rerun or manual dispatch (not a
partial failed-jobs rerun) when rebuilding an entire artifact set.

The current tutorial's edition baseline remains documented; CI independently
tests its examples against the actual source snapshot and records both SHAs.
The Stage0 Rust CLI and example runner are built from the tracked snapshot made by
`book/tools/prepare-demo-workspace.sh --compiler-ref HEAD`: this helper creates
a teaching-only placeholder for the missing root workspace member in the
isolated copy. It never copies or ships a user's untracked `natk/`.
The distributed CLI and LSP come from their real separate tracked manifests.
Stage0 compiles the native compiler Core module without executing it. Three
actual self-compiles run through the tracked bounded standard WASI Preview 2
adapter and Wasmtime, each with an explicit input/arena/block capacity and
five-minute timeout. The large bundle previously exceeded the interpreter's
60-billion-fuel limit; changing runtime keeps the full fixed-point proof,
strict raw Core validation and byte comparison. The small independent sample
and diagnostic checks still use the Core example runner.

## Verified compiler feature compositions

The independent `compiler-variants` job reuses the site job's exact
same-run native full compiler fixed point. It verifies all three raw stages,
the pinned compiler source bundle, and that the existing P2 command embeds
the byte-identical full compiler, then builds actual restricted compiler
Wasm artifacts from the same commit. No additional Rust build or extra
worktree inside the job is needed. The internal seed is retained for one day.

The verified Actions artifact
`compiler-variants-<full-commit-sha>-<run-attempt>-verified` contains:

- `full.wasm`: the existing verified full compiler;
- `browser.wasm`: Core-only compiler;
- `p1.wasm`, `p2.wasm`, `p3.wasm`: Core plus exactly the named WASI target;
- deterministic per-compiler source/build manifests, `compiler-proof.json`,
  and `SHA256SUMS`.

Every artifact is checked against the native memoryless compiler ABI; actual
runtime tests compare Core outputs and execute the enabled WASI outputs,
reject omitted valid WASI targets without publication, and exercise safety
negative cases. The browser compiler also reproduces itself byte-for-byte.
If the reviewed source overlay is stale, the separate job fails rather than
silently claiming omitted features or substituting an old compiler. These
artifacts are available from that run's Actions artifacts. They are **not**
a sixth per-commit prerelease ZIP and do not replace the existing full
Playground compiler or alter the immutable publication/Pages gates.

The CLI's explicit `natk compiler build` command can build the same
composition from a trusted pinned checkout and verified compiler command,
without affecting application `natk build --profile release|debug`.
See [Natk CLI](../natk-cli/README.md#build-the-compiler-itself).

## Optional production Playground deployment

Publishing a GitHub ZIP **does not** update live Cloudflare Pages. The deploy
job is disabled by default. The owner has authorized reuse of the existing
account-scoped Pages credential for this separate Playground project. Enable the
job only after obtaining that authorization and configuring:

- Variable `NATK_PLAYGROUND_DEPLOY=true` (independent of Book deployment).
- Variable `NATK_BOOK_CLOUDFLARE_ACCOUNT_ID`: the existing verified Book account.
- Secret `NATK_BOOK_CLOUDFLARE_API_TOKEN`: the already approved account-scoped
  Pages Write token. Never copy the token into a file or GitHub variable.

The job first verifies the published asset checksum and compiler proof revision,
then installs pinned Wrangler without deployment credentials. The credentialed
step requires the verified account, current main revision, exact existing
`natk-playground` name and `natk-playground.pages.dev` subdomain, and production
branch `main` returned by Cloudflare. Any different branch fails closed and is
reported for review. It does not create a project or change project settings.
It also compares live compiler proof, compiler bytes, and homepage bytes to the
verified artifact after publication. Only successfully published main artifacts
are eligible. Do not grant unrelated Cloudflare access.


## Optional production Tutorial Book deployment

The existing production site is [The Natk Tutorial Book](https://natk-book.pages.dev/).
Its separate Actions deployment job runs only for main, after all source-matched
artifact tests and immutable GitHub release publication succeed. It is disabled
until explicitly configured. It never creates a project, changes its settings,
or deploys to the Playground.

Configure the repository's Actions settings only after obtaining approval for
the token's actual permissions:

- Variable `NATK_BOOK_DEPLOY=true`.
- Variable `NATK_BOOK_CLOUDFLARE_ACCOUNT_ID`: the already verified Cloudflare
  account for the existing `natk-book` project.
- Secret `NATK_BOOK_CLOUDFLARE_API_TOKEN`: a dedicated Cloudflare API token with
  Account → Cloudflare Pages → Edit (API permission name: Pages Write), limited
  to that one account. No other Cloudflare permissions are requested.

Cloudflare's documented Pages Write permission is account-scoped and permits
creating, editing and deleting Pages projects in the selected account; it is
not a durable token restricted to this one Pages project. The workflow narrows
its own operation with exact project name, ID, subdomain and production branch
checks. That guard is **not** a restriction on the token's underlying API
capabilities. See [Direct Upload CI](https://developers.cloudflare.com/pages/how-to/use-direct-upload-with-continuous-integration/)
and [token permissions](https://developers.cloudflare.com/fundamentals/api/reference/permissions/).
Do not use a Global API Key, a temporary project asset-upload JWT, or store a
token in source, a GitHub variable, command output, or a build artifact.

Before receiving any credential, the deployment gate checks the exact ZIP
checksum sidecar, regular-file-only archive paths (no symlinks, traversal or
Functions/routing files), complete SHA-256 manifest, source revision, compiler
and book snapshot SHAs, and homepage title. It extracts to a new static-only
directory. The release job has already validated the complete set of five
archives. Old main-job reruns cannot deploy after newer commits have arrived.
The deploy step verifies the existing project `natk-book` (ID
`0f877c58-b3a5-4062-be15-ae4a092a9cbd`, production branch `main`, subdomain
`natk-book.pages.dev`), uses pinned Wrangler 4.177.0, then validates the public
BUILD.json and homepage bytes. The dedicated token is not used in the local
archive verification or live public verification steps.

Run the gate locally without credentials or external publication:

```sh
python3 ci/test-book-deploy.py
python3 ci/verify-book-deploy.py natk-tutorial-<sha>.zip \
  natk-tutorial-<sha>.zip.sha256 <sha> /new/book-static
```

## GitHub Pages Tutorial Book mirror

The same verified static tutorial archive is also published to
<https://oligamiq.github.io/natk/>. The public `oligamiq/natk` repository has
Pages configured with GitHub Actions as its source (`build_type=workflow`),
and its `github-pages` deployment environment allows only the main branch.
Do not set a custom domain or copy Cloudflare credentials into this workflow.

`prepare-book-github` depends on the successful `site` job rather than native
release publication. It reruns the same checksum, manifest and snapshot gate
used by Cloudflare, extracts only the vetted book files and uses the official
pinned upload-pages-artifact action. No archive content is changed after
verification. The narrowly scoped `deploy-book-github` job receives GitHub's
built-in Pages and OIDC permissions only, confirms current main, and deploys
that artifact with the official pinned deploy-pages action. It verifies the
exact project URL, BUILD.json source revision and homepage/manifest hashes
against the extracted artifact. Cloudflare Pages and Playground remain
independent. The generated 404 is normalized before archiving to a standalone
page that does not request resources from a repository-owner site's root.

The tutorial artifact also contains only the verified compiler/worker dependency closure from the already built Playground distribution, marked exact complete source examples, and their linked-module metadata. `package-runner.py` checks the exact source revision, fixed-point proof, generated compiler pins and file hashes; then `check-runner.mjs` runs the actual in-book buttons against the same artifact at both mounts. Engine assets load only after explicit clicks. The strict ordinary worker rejects host imports. The verified Web reporting route permits only the validated diagnostic callback and its artifact-bound map; no general host access. Its runtime helper and explicit compiler capability pin are included and verified in the same book artifact. Timeouts and Stop terminate workers. No separate compiler build, external script, or hosting-dependent patch is used.

The HTML is tested using actual Chrome and local HTTP mounts at both `/` and
`/natk/`, including relative links, search index/results, Natk syntax colors,
and a deeply missing URL's custom 404 return link. Both hosts receive the same
artifact, not differently patched mirrors. Reproduce locally:

```sh
mdbook build book
python3 book/tools/fix-404-base.py target/tutorial-book
python3 book/tools/check-subpath.py target/tutorial-book
```

## Local non-publishing checks

```sh
actionlint .github/workflows/peripheral-tools.yml
shellcheck ci/*.sh
# Exact current source/commit snapshot, tracked files only:
book/tools/prepare-demo-workspace.sh --compiler-ref HEAD /new/snapshot
cargo build --locked --release --manifest-path /new/snapshot/source/Cargo.toml -p natk-core --example run --target-dir /new/core-target
cargo build --locked --release --manifest-path /new/snapshot/source/natk-cli/Cargo.toml --target-dir /new/cli-target
bash ci/build-browser-compiler.sh /new/snapshot /new/cli-target/release/natk /new/core-target/release/examples/run /new/browser-evidence
python3 playground/package.py --compiler /new/browser-evidence/stage1.wasm --verified-evidence /new/browser-evidence --dist /new/browser-dist
NATK_EVIDENCE=/new/browser-evidence NATK_DIST=/new/browser-dist node --test playground/tests/core.test.mjs playground/tests/syntax.test.mjs
node playground/tests/browser.test.mjs /new/browser-dist
```

The browser artifacts require the pinned WABT JS and notices; the helper
`ci/install-linux-tools.sh` downloads checked official tools onto an ephemeral
Linux Actions runner. Package creation accepts a trusted fixed-point evidence
directory only if its bundle and revision match the exact checked-out sources,
three Wasm generations agree and validate, and the native sample Wasm validates.
CI additionally builds those generations and verifies the independent browser
runs before publication. Do not present a historical/pinned compiler as an
updated compiler.
